#[cfg(feature = "compat")]
use pinocchio::account::{Ref, RefMut};
use {
    crate::require,
    core::{marker::PhantomData, ops::Deref},
    pinocchio::{
        account::{AccountView, NOT_BORROWED},
        address::Address,
    },
    solana_program_error::{ProgramError, ProgramResult},
};

/// Zero-cost CPI handle that borrows an anchor account at the Rust level.
///
/// Obtained via [`AnchorAccount::cpi_handle`] (shared borrow) or by erasing a
/// [`CpiHandleMut`] produced from [`AnchorAccount::cpi_handle_mut`].
/// Handles participate in raw `AccountView` borrow validation before CPI by
/// default. Wrappers with their own borrow-state discipline may opt out when
/// the CPI account meta guarantees the callee cannot mutate the account.
///
/// Deliberately does NOT implement `Deref<Target = AccountView>` to
/// prevent accidental use with pinocchio's checked invoke builders.
/// The view is copied; the lifetime marker keeps the source account borrowed.
///
/// ```compile_fail,E0502
/// use anchor_lang::AnchorAccount;
/// fn conflicting_handles(account: &mut impl AnchorAccount) {
///     let readonly = account.cpi_handle();
///     let writable = account.cpi_handle_mut();
///     let _ = (readonly, writable);
/// }
/// ```
#[derive(Clone, Copy)]
pub struct CpiHandle<'a> {
    view: AccountView,
    _borrow: PhantomData<&'a AccountView>,
    writable: bool,
    /// CPI meta signer bit. Defaults to the transaction view; set via
    /// [`CpiHandle::as_signer`] for PDA remaining accounts.
    signer: bool,
    borrow_check: bool,
    relax_readonly_borrow: bool,
}

/// Typed mutable CPI handle for API-facing CPI account structs.
///
/// This carries the exclusive-borrow provenance at construction time, then
/// erases into [`CpiHandle`] for invocation.
///
/// ```compile_fail,E0502
/// use anchor_lang::AnchorAccount;
/// fn conflicting_handles(account: &mut impl AnchorAccount) {
///     let writable = account.cpi_handle_mut().into_readonly();
///     let readonly = account.cpi_handle();
///     let _ = (writable, readonly);
/// }
/// ```
#[derive(Clone, Copy)]
pub struct CpiHandleMut<'a> {
    view: AccountView,
    _borrow: PhantomData<&'a AccountView>,
    signer: bool,
    borrow_check: bool,
}

pub(crate) struct CpiBorrowGuard {
    borrow_state: *mut u8,
    restore_to: u8,
}

impl<'a> CpiHandle<'a> {
    #[inline(always)]
    pub fn readonly(view: &'a AccountView) -> Self {
        Self::readonly_with_borrow_check(view, true)
    }

    #[inline(always)]
    pub(crate) fn readonly_with_borrow_check(view: &'a AccountView, borrow_check: bool) -> Self {
        Self::readonly_with_flags(view, borrow_check, false)
    }

    #[inline(always)]
    pub(crate) fn readonly_with_flags(
        view: &'a AccountView,
        borrow_check: bool,
        relax_readonly_borrow: bool,
    ) -> Self {
        Self {
            view: *view,
            _borrow: PhantomData,
            writable: false,
            signer: view.is_signer(),
            borrow_check,
            relax_readonly_borrow,
        }
    }

    #[inline(always)]
    pub fn writable(view: &'a mut AccountView) -> Self {
        Self::writable_with_borrow_check(view, true)
    }

    #[inline(always)]
    pub(crate) fn writable_with_borrow_check(view: &'a AccountView, borrow_check: bool) -> Self {
        Self {
            view: *view,
            _borrow: PhantomData,
            writable: true,
            signer: view.is_signer(),
            borrow_check,
            relax_readonly_borrow: false,
        }
    }

    /// The account's on-chain address.
    ///
    /// Returns a reference with the inner `'a` lifetime so callers can
    /// build `InstructionAccount<'a>` values without tying the result to
    /// the borrow of `&self`.
    #[inline(always)]
    pub fn address(&self) -> &'a Address {
        // SAFETY: the runtime address is immutable and the handle retains its source borrow.
        unsafe { &(*self.view.account_ptr()).address }
    }

    /// Whether this handle was obtained via `cpi_handle_mut`.
    #[inline(always)]
    pub fn is_writable(&self) -> bool {
        self.writable
    }

    /// Whether this handle should be marked as a signer in CPI account metas.
    ///
    /// Defaults to the underlying transaction view. PDA remaining accounts
    /// that will be signed via [`crate::CpiContext::with_signer`] should call
    /// [`CpiHandle::as_signer`] so the callee sees a signer meta.
    #[inline(always)]
    pub fn is_signer(&self) -> bool {
        self.signer
    }

    /// Mark this handle as a signer for CPI account metas.
    ///
    /// Transaction signers are already detected from the view. Use this for
    /// PDA remaining accounts: `with_remaining_accounts` copies
    /// [`CpiHandle::is_signer`] onto each remaining `InstructionAccount`, and
    /// `invoke_signed` still requires matching [`crate::CpiContext::with_signer`]
    /// seeds at runtime.
    #[must_use]
    #[inline(always)]
    pub fn as_signer(mut self) -> Self {
        self.signer = true;
        self
    }

    /// Erase to a readonly CPI handle.
    ///
    /// Used by `#[account_meta(duplicate_readonly)]` so a `CpiHandle` or
    /// `CpiHandleMut` field can emit a second readonly meta/handle pair.
    #[inline(always)]
    pub fn into_readonly(self) -> CpiHandle<'a> {
        Self {
            writable: false,
            ..self
        }
    }

    /// Access the underlying `AccountView` for CPI account construction.
    ///
    /// Restricted to the crate so external code cannot extract the view
    /// and pass it to pinocchio's checked invoke.
    #[inline(always)]
    pub(crate) fn account_view(&self) -> &AccountView {
        &self.view
    }

    #[inline(always)]
    pub(crate) fn requires_borrow_check(&self) -> bool {
        self.borrow_check
    }

    #[inline(always)]
    pub(crate) fn enter_cpi(&self) -> Option<CpiBorrowGuard> {
        if !self.writable && self.relax_readonly_borrow {
            let borrow_state = self.view.account_ptr().cast_mut().cast::<u8>();
            // Mutable Slab wrappers pin the runtime borrow state at `0` while
            // the wrapper is alive. For readonly CPIs that state is too
            // strong: the callee only needs shared borrows, and readonly metas
            // prevent writes. Downgrade to a single shared borrow for the CPI
            // and restore the original state afterwards; it is not always `0`
            // (e.g. a `SerializedAccount` after `release_borrow()`).
            let restore_to = unsafe { *borrow_state };
            unsafe { *borrow_state = NOT_BORROWED - 1 };
            Some(CpiBorrowGuard {
                borrow_state,
                restore_to,
            })
        } else {
            None
        }
    }
}

impl<'a> CpiHandleMut<'a> {
    #[inline(always)]
    pub fn writable(view: &'a mut AccountView) -> Self {
        Self::writable_with_borrow_check(view, true)
    }

    #[inline(always)]
    pub(crate) fn without_borrow_check(view: &'a AccountView) -> Self {
        Self::writable_with_borrow_check(view, false)
    }

    #[inline(always)]
    fn writable_with_borrow_check(view: &'a AccountView, borrow_check: bool) -> Self {
        Self {
            view: *view,
            _borrow: PhantomData,
            signer: view.is_signer(),
            borrow_check,
        }
    }

    /// The account's on-chain address.
    #[inline(always)]
    pub fn address(&self) -> &'a Address {
        // SAFETY: the runtime address is immutable and the handle retains its source borrow.
        unsafe { &(*self.view.account_ptr()).address }
    }

    /// Mutable handles always erase to writable CPI handles.
    #[inline(always)]
    pub fn is_writable(&self) -> bool {
        true
    }

    /// Whether this handle should be marked as a signer in CPI account metas.
    ///
    /// See [`CpiHandle::is_signer`].
    #[inline(always)]
    pub fn is_signer(&self) -> bool {
        self.signer
    }

    /// Mark this handle as a signer for CPI account metas.
    ///
    /// See [`CpiHandle::as_signer`].
    #[must_use]
    #[inline(always)]
    pub fn as_signer(mut self) -> Self {
        self.signer = true;
        self
    }

    /// Erase to a readonly [`CpiHandle`].
    ///
    /// Used by `#[account_meta(duplicate_readonly)]` so a writable field can
    /// still emit a second readonly meta/handle pair.
    #[inline(always)]
    pub fn into_readonly(self) -> CpiHandle<'a> {
        CpiHandle::from(self).into_readonly()
    }
}

impl<'a> From<CpiHandleMut<'a>> for CpiHandle<'a> {
    #[inline(always)]
    fn from(handle: CpiHandleMut<'a>) -> Self {
        Self {
            view: handle.view,
            _borrow: PhantomData,
            writable: true,
            signer: handle.signer,
            borrow_check: handle.borrow_check,
            relax_readonly_borrow: false,
        }
    }
}

impl Drop for CpiBorrowGuard {
    fn drop(&mut self) {
        unsafe { *self.borrow_state = self.restore_to };
    }
}

pub(crate) fn enter_cpi<'a>(handles: &[CpiHandle<'a>]) -> crate::Vec<CpiBorrowGuard> {
    let mut guards = crate::Vec::new();
    for handle in handles {
        if let Some(guard) = handle.enter_cpi() {
            guards.push(guard);
        }
    }
    // Guards for the same account must restore LIFO, and a Vec drops front to back
    guards.reverse();
    guards
}

/// Collect the named CPI accounts and optional-account sentinel flags.
pub trait ToCpiAccounts<'a> {
    fn to_instruction_accounts(
        &self,
    ) -> Result<crate::Vec<pinocchio::instruction::InstructionAccount<'a>>, ProgramError>;

    fn to_cpi_handles(&self) -> Result<crate::Vec<CpiHandle<'a>>, ProgramError>;

    fn optional_account_sentinel_flags(&self) -> Result<crate::Vec<bool>, ProgramError>;
}

/// A loaded account wrapper. Custom wrappers implement [`GetAddress`] and
/// [`GetOptionalAddress`] so constraints can read the underlying account address.
pub trait AnchorAccount: GetAddress + Deref<Target = Self::Data> + Sized {
    type Data;

    /// Whether this account wrapper requires the transaction account meta to
    /// be marked as a signer in generated clients and CPI account structs.
    const IS_SIGNER: bool = false;

    /// Minimum account data length for this type. When > 0, PDA
    /// verification can skip `sol_curve_validate_point`: a non-empty
    /// account was created via CreateAccount/Allocate (which requires
    /// signing), and `invoke_signed` already includes the curve check.
    ///
    /// Non-empty wrappers override this with their schema-specific minimum.
    /// UncheckedAccount / zero-data wrappers leave it at `0` (forces the curve
    /// check).
    const MIN_DATA_LEN: usize = 0;

    /// Whether readonly CPI handles borrowed from a mutable wrapper need their
    /// runtime borrow marker temporarily relaxed during CPI entry.
    ///
    /// Wrappers that keep an exclusive marker alive after `load_mut()` (for
    /// example `Account<T>` / `Slab<H, T>` and `SerializedAccount<T, S>`)
    /// override this so derive-generated readonly CPI accounts can preserve
    /// compatibility without reopening writable aliasing.
    const RELAX_READONLY_CPI_BORROW_FROM_MUT: bool = false;

    /// Load an account for read-only access.
    ///
    /// Wrappers that expose typed references into the account data must
    /// hold a shared borrow on the account's runtime `borrow_state` for as
    /// long as those references can exist, and fail if the account is
    /// exclusively borrowed. Every view of an aliased account shares that
    /// byte, so this is what rejects a conflicting alias.
    fn load(view: AccountView) -> core::result::Result<Self, ProgramError>;

    /// Load an account for mutable access.
    ///
    /// Wrappers that expose typed references into the account data must
    /// hold an exclusive borrow on the account's runtime `borrow_state`
    /// for as long as those references can exist, and fail if any other
    /// borrow is live.
    ///
    /// Default impl validates `is_writable` and delegates to `load()`, so it
    /// takes no exclusive borrow. That is only correct for wrappers that
    /// never write account data. A wrapper that mutates data or writes it
    /// back in [`exit`](Self::exit) must override this. Otherwise two
    /// mutable fields given the same account both load: an in-place wrapper
    /// writes through a live alias, and a write-back wrapper loses the
    /// earlier write at `exit`.
    /// Data-carrying wrappers (`Account<T>`, `BorshAccount<T>`, `Slab<H, T>`)
    /// override to take the exclusive borrow and derive write provenance.
    /// `Signer` overrides with a fused `is_signer` + `is_writable` check.
    #[inline(always)]
    fn load_mut(view: AccountView) -> core::result::Result<Self, ProgramError> {
        if !view.is_writable() {
            return Err(crate::ErrorCode::ConstraintMut.into());
        }
        Self::load(view)
    }

    fn account(&self) -> &AccountView;

    /// Persist account state at the end of the instruction.
    ///
    /// Write-back wrappers (for example `BorshAccount<T>`, which serializes
    /// its data here) must have taken the exclusive borrow in
    /// [`load_mut`](Self::load_mut). That borrow is v2's only protection
    /// against the same account being passed for two mutable fields.
    fn exit(&mut self) -> ProgramResult {
        Ok(())
    }

    /// v1-compatible alias for the account address.
    #[cfg(feature = "compat")]
    #[inline(always)]
    fn key(&self) -> crate::solana_program::pubkey::Pubkey {
        *self.account().address()
    }

    /// Obtain a read-only CPI handle for this account.
    ///
    /// The handle borrows `self`, preventing mutable typed access while
    /// it is alive. The handle's `is_writable` flag is `false`.
    #[inline(always)]
    fn cpi_handle(&self) -> CpiHandle<'_> {
        CpiHandle::readonly(self.account())
    }

    /// Obtain a writable CPI handle for this account.
    ///
    /// The handle borrows `self` mutably, preventing any typed access
    /// while it is alive.
    ///
    /// # Panics
    ///
    /// Panics if the underlying account is not marked writable in
    /// the transaction.
    #[inline(always)]
    fn cpi_handle_mut(&mut self) -> CpiHandleMut<'_> {
        self.try_cpi_handle_mut()
            .expect("cpi_handle_mut called on a read-only account")
    }

    /// Fallible variant of [`cpi_handle_mut`](Self::cpi_handle_mut).
    ///
    /// Returns [`ProgramError::InvalidArgument`] when the underlying account
    /// is not marked writable in the transaction.
    #[inline(always)]
    fn try_cpi_handle_mut(&mut self) -> Result<CpiHandleMut<'_>, ProgramError> {
        require!(self.account().is_writable(), ProgramError::InvalidArgument);
        Ok(CpiHandleMut::writable_with_borrow_check(
            self.account(),
            true,
        ))
    }
}

/// Account wrapper capability for `#[account(realloc = ...)]`.
///
/// The derive emits a call to this trait instead of deciding realloc safety
/// from syntactic type names. That lets rustc resolve aliases and wrapper
/// forwards normally: unsupported wrappers simply do not implement the trait.
pub trait AccountRealloc: AnchorAccount {
    fn realloc_account(
        &mut self,
        new_space: usize,
        payer: AccountView,
        zero: bool,
    ) -> ProgramResult;
}

/// Account wrapper capability for `#[account(close = ...)]`.
///
/// The derive emits a call to this trait instead of deciding close support
/// from syntactic type names. That lets rustc resolve aliases and wrapper
/// forwards normally: unsupported wrappers (notably `UncheckedAccount`)
/// simply do not implement the trait.
#[diagnostic::on_unimplemented(
    message = "`#[account(close = ...)]` is not supported on `UncheckedAccount`",
    note = "use a typed account wrapper or close the raw account manually"
)]
pub trait AccountClose: AnchorAccount {
    fn close(&mut self, destination: AccountView) -> ProgramResult;
}

/// Account-like value that can be passed into a CPI account struct.
///
/// This is the v2 equivalent of v1's `ToAccountInfo` for CPI construction:
/// callers get a [`CpiHandle`] instead of cloning an `AccountInfo`.
pub trait ToCpiHandle {
    fn to_cpi_handle(&self) -> CpiHandle<'_>;
}

/// Account-like value that can be passed into a writable CPI account slot.
pub trait ToCpiHandleMut {
    fn try_to_cpi_handle_mut(&mut self) -> Result<CpiHandleMut<'_>, ProgramError>;

    #[inline(always)]
    fn to_cpi_handle_mut(&mut self) -> CpiHandleMut<'_> {
        self.try_to_cpi_handle_mut()
            .expect("to_cpi_handle_mut called on a read-only account")
    }
}

impl<T: ToCpiHandle + ?Sized> ToCpiHandle for &T {
    #[inline(always)]
    fn to_cpi_handle(&self) -> CpiHandle<'_> {
        (*self).to_cpi_handle()
    }
}

impl<T: ToCpiHandle + ?Sized> ToCpiHandle for &mut T {
    #[inline(always)]
    fn to_cpi_handle(&self) -> CpiHandle<'_> {
        (**self).to_cpi_handle()
    }
}

impl<T: ToCpiHandleMut + ?Sized> ToCpiHandleMut for &mut T {
    #[inline(always)]
    fn try_to_cpi_handle_mut(&mut self) -> Result<CpiHandleMut<'_>, ProgramError> {
        (**self).try_to_cpi_handle_mut()
    }
}

impl ToCpiHandle for CpiHandle<'_> {
    #[inline(always)]
    fn to_cpi_handle(&self) -> CpiHandle<'_> {
        *self
    }
}

impl ToCpiHandle for CpiHandleMut<'_> {
    #[inline(always)]
    fn to_cpi_handle(&self) -> CpiHandle<'_> {
        (*self).into()
    }
}

impl ToCpiHandleMut for CpiHandleMut<'_> {
    #[inline(always)]
    fn try_to_cpi_handle_mut(&mut self) -> Result<CpiHandleMut<'_>, ProgramError> {
        Ok(*self)
    }
}

impl ToCpiHandle for AccountView {
    #[inline(always)]
    fn to_cpi_handle(&self) -> CpiHandle<'_> {
        CpiHandle::readonly(self)
    }
}

impl ToCpiHandleMut for AccountView {
    #[inline(always)]
    fn try_to_cpi_handle_mut(&mut self) -> Result<CpiHandleMut<'_>, ProgramError> {
        require!(self.is_writable(), ProgramError::InvalidArgument);
        Ok(CpiHandleMut::writable(self))
    }
}

/// Account-like value that can provide its on-chain address.
///
/// This is intentionally implemented blanketly for every [`AnchorAccount`]:
/// `AnchorAccount::account()` already exposes the underlying `AccountView`,
/// so typed account wrappers can all be used uniformly as address
/// field references in generated constraint code.
pub trait AccountAddress {
    fn account_address(&self) -> &Address;
}

impl<T: AnchorAccount> AccountAddress for T {
    #[inline(always)]
    fn account_address(&self) -> &Address {
        self.account().address()
    }
}

impl<T: AccountAddress> AccountAddress for Option<T> {
    #[inline(always)]
    fn account_address(&self) -> &Address {
        self.as_ref()
            .expect("optional account is None")
            .account_address()
    }
}

/// v1-compatible utility methods for raw remaining-account views.
#[cfg(feature = "compat")]
pub trait AccountViewCompat {
    fn key(&self) -> crate::solana_program::pubkey::Pubkey;

    fn data_is_empty(&self) -> bool;

    fn try_data_len(&self) -> Result<usize, ProgramError>;

    fn try_borrow_data(&self) -> Result<Ref<'_, [u8]>, ProgramError>;

    fn try_borrow_mut_data(&mut self) -> Result<RefMut<'_, [u8]>, ProgramError>;
}

#[cfg(feature = "compat")]
impl AccountViewCompat for AccountView {
    #[inline(always)]
    fn key(&self) -> crate::solana_program::pubkey::Pubkey {
        *self.address()
    }

    #[inline(always)]
    fn data_is_empty(&self) -> bool {
        self.data_len() == 0
    }

    #[inline(always)]
    fn try_data_len(&self) -> Result<usize, ProgramError> {
        Ok(self.data_len())
    }

    #[inline(always)]
    fn try_borrow_data(&self) -> Result<Ref<'_, [u8]>, ProgramError> {
        self.try_borrow()
    }

    #[inline(always)]
    fn try_borrow_mut_data(&mut self) -> Result<RefMut<'_, [u8]>, ProgramError> {
        self.try_borrow_mut()
    }
}

/// Mutability guard for the [`Lamports`] mutators.
///
/// The default implementation requires only the transaction-level writable
/// bit (`AccountView::is_writable`). Wrappers that record whether they were
/// loaded through [`AnchorAccount::load_mut`] — `Account<T>` / `Slab<H, T>`
/// and `BorshAccount<T>` / `SerializedAccount<T, S>` — override
/// [`LamportsMutable::try_assert_lamports_mutable`] to enforce that
/// provenance as well, so a read-only wrapper cannot be mutated even when
/// the same account was supplied writable elsewhere in the instruction.
pub trait LamportsMutable: AsRef<AccountView> {
    #[inline(always)]
    fn try_assert_lamports_mutable(&self) -> Result<(), ProgramError> {
        if !self.as_ref().is_writable() {
            return Err(crate::ErrorCode::ConstraintMut.into());
        }
        Ok(())
    }
}

impl LamportsMutable for AccountView {}

/// Lamports related utility methods for accounts.
pub trait Lamports: LamportsMutable {
    /// Get the lamports of the account.
    #[inline(always)]
    fn get_lamports(&self) -> u64 {
        self.as_ref().lamports()
    }

    /// Add lamports to the account.
    ///
    /// This method is useful for transferring lamports from a PDA.
    ///
    /// # Requirements
    ///
    /// 1. The account must be marked `mut`.
    /// 2. The total lamports before the transaction must equal the total
    ///    lamports after the transaction.
    ///
    /// See [`Lamports::sub_lamports`] for subtracting lamports.
    #[inline(always)]
    fn add_lamports(&mut self, amount: u64) -> Result<&mut Self, ProgramError> {
        self.try_assert_lamports_mutable()?;
        let mut view = *self.as_ref();
        view.set_lamports(
            self.get_lamports()
                .checked_add(amount)
                .ok_or(ProgramError::ArithmeticOverflow)?,
        );
        Ok(self)
    }

    /// Subtract lamports from the account.
    ///
    /// This method is useful for transferring lamports from a PDA.
    ///
    /// # Requirements
    ///
    /// 1. The account must be owned by the executing program.
    /// 2. The account must be marked `mut`.
    /// 3. The total lamports before the transaction must equal the total
    ///    lamports after the transaction.
    ///
    /// See [`Lamports::add_lamports`] for adding lamports.
    #[inline(always)]
    fn sub_lamports(&mut self, amount: u64) -> Result<&mut Self, ProgramError> {
        self.try_assert_lamports_mutable()?;
        let mut view = *self.as_ref();
        view.set_lamports(
            self.get_lamports()
                .checked_sub(amount)
                .ok_or(ProgramError::ArithmeticOverflow)?,
        );
        Ok(self)
    }
}

impl<T: LamportsMutable> Lamports for T {}

/// Declares which program owns accounts of this data type.
///
/// For your own program's types, `#[account]` generates this automatically
/// from the program's declared ID.
///
/// External crates implement this with their program's address:
/// ```ignore
/// impl Owner for TokenAccountData {
///     const OWNER: Address = Token::ID;
/// }
/// ```
pub trait Owner {
    const OWNER: Address;
}

/// Declares the on-chain address for a program marker type.
///
/// `Address` is re-exported from `pinocchio`, which itself re-exports
/// `solana_address::Address`. That means built-in markers such as
/// `Token::id()` and `System::id()` can be passed directly to modern Solana
/// instruction APIs that use `Address` or compatibility aliases named
/// `Pubkey`.
pub trait Id {
    fn id() -> Address;
    /// Well-known base58 program address for IDL emission. Empty string
    /// signals "no address to advertise in the IDL" — consumed by
    /// `IdlAccountType::__IDL_ADDRESS` on `Program<T>` and converted to
    /// `None` there.
    const IDL_ADDRESS: &'static str = "";
}

/// Declares multiple valid on-chain addresses for an interface program marker.
pub trait Ids {
    fn ids() -> &'static [Address];
}

pub trait Discriminator {
    const DISCRIMINATOR: &'static [u8];
}

/// Client-side account deserialization. Mirrors v1 anchor-lang's trait so
/// `anchor-client` can fetch raw account bytes and decode them into the
/// user's `#[account]` struct. Generated account impls expect `buf` to start
/// at the full account bytes, including the reserved discriminator prefix. The
/// `#[account]` macro emits two impl bodies:
///
///   - Borsh mode (`#[account(borsh)]`): check disc, run `BorshDeserialize`.
///   - Pod mode (default): check disc, `bytemuck::pod_read_unaligned` on
///     the post-disc bytes.
///
/// Not used by the on-chain account wrappers (`BorshAccount` / `Slab`),
/// which read directly from `AccountView` borrows; this is purely the
/// off-chain client helper.
pub trait AccountDeserialize: Sized {
    /// Verify the leading discriminator and decode. Generated impls perform
    /// the discriminator check; the default forwards to
    /// `try_deserialize_unchecked`.
    fn try_deserialize(buf: &mut &[u8]) -> Result<Self, ProgramError> {
        Self::try_deserialize_unchecked(buf)
    }

    /// Decode without verifying the discriminator. Generated account impls
    /// still skip over the reserved discriminator region before decoding the
    /// payload, but they do not check the prefix bytes. Used during
    /// initialization when the bytes are zero or otherwise not yet stamped
    /// with the disc.
    fn try_deserialize_unchecked(buf: &mut &[u8]) -> Result<Self, ProgramError>;
}

/// Wrapper-level init: creates the on-chain account and returns a loaded
/// `Self`. `Slab<H, T>` and `BorshAccount<T>` get this automatically;
/// custom wrappers implement it directly.
pub trait AccountInitialize: Sized {
    type Params<'a>: Default;

    fn create_and_initialize<'a>(
        payer: AccountView,
        account: AccountView,
        space: usize,
        owner: &Address,
        params: &Self::Params<'a>,
        signer_seeds: Option<&[&[u8]]>,
        payer_signer_seeds: Option<&[&[u8]]>,
    ) -> Result<Self, ProgramError>;
}

/// Marker for account wrappers that may be allocated with an explicit
/// foreign owner through `#[account(init, owner = ...)]`.
///
/// Typed account wrappers intentionally do not implement this: their init
/// paths stamp and load Anchor-owned data, so they must stay owned by the
/// current program. `UncheckedAccount` is the escape hatch for allocating
/// bytes that a foreign program will initialize or validate later.
pub trait ForeignOwnerInit: AccountInitialize {}

// ---------------------------------------------------------------------------
// Extensible constraint system
// ---------------------------------------------------------------------------

/// A namespaced constraint on account type `A`. In `#[account(ns::key = expr)]`,
/// the derive passes `expr` directly to the hook as `V`. For example, a
/// numeric constraint can take `u64` by value and a hook that borrows an
/// account view can take `&AccountView`. Each hook defaults to `Ok(())`.
///
/// # Lifecycle mapping
///
/// For a custom constraint, the derive calls the following hooks.
///
/// | `#[account(...)]` spelling                         | Methods called        |
/// |----------------------------------------------------|-----------------------|
/// | `ns::key = v` (non-init field)                     | `check`               |
/// | `init, ns::key = v`                                | `init`                |
/// | `init_if_needed, ns::key = v` (creating)           | `init`, then `check`  |
/// | `init_if_needed, ns::key = v` (already exists)     | `check`               |
/// | `update(ns::key = v)`                              | `update` (post-validation) |
/// | Any of the above                                    | `exit` (exit phase)  |
///
/// On a constrained field of type `Option<A>`, the derive calls hooks on
/// the inner `A` when present and skips them when the field is `None`.
/// An optional account used as the *value* of a constraint is passed to the
/// hook. For example, SPL's `mint::authority = authority` check accepts an
/// `Option<Signer>` field through [`GetOptionalAddress`] and returns
/// [`ConstraintAccountIsNone`](crate::ErrorCode::ConstraintAccountIsNone)
/// if the expected authority is absent.
///
/// # Extending with third-party constraints
///
/// The derive resolves `my_ns::min_balance` to `my_ns::MinBalanceConstraint`.
/// This marker compares a system account's balance with a `u64` minimum.
///
/// ```
/// use anchor_lang::prelude::*;
/// # declare_id!("11111111111111111111111111111111");
/// # fn main() {}
///
/// pub mod my_ns {
///     use anchor_lang::prelude::*;
///
///     pub struct MinBalanceConstraint;
///
///     impl AccountConstraint<SystemAccount, u64> for MinBalanceConstraint {
///         fn check(account: &SystemAccount, min: u64) -> Result<()> {
///             if account.account().lamports() < min {
///                 return Err(ProgramError::InsufficientFunds);
///             }
///             Ok(())
///         }
///     }
/// }
///
/// #[derive(Accounts)]
/// pub struct MyInstruction {
///     #[account(my_ns::min_balance = 1_000_000)]
///     pub wallet: SystemAccount,
/// }
/// ```
///
/// For address comparisons, a bound of `V: GetOptionalAddress` accepts
/// addresses, account wrappers, and optional accounts, including references
/// to them. Use `V: GetAddress` when the value must always have an address.
pub trait AccountConstraint<A, V> {
    /// Runs after [`AccountInitialize::create_and_initialize`] on `init`
    /// and on the create branch of `init_if_needed`. The hook can write
    /// additional state to the new account.
    ///
    /// Within one `Accounts` struct, the derive first loads fields without
    /// `init` or `init_if_needed`, then processes the `init` and `init_if_needed`
    /// fields in declaration order. For each newly created account, the derive
    /// runs its custom `init` hooks in the order the constraints appear on that field.
    ///
    /// In the constraint expression, a read-only sibling has type `&T` and a
    /// mutable sibling has type `&mut T`, where `T` is its declared field type.
    #[inline(always)]
    #[allow(unused_variables)]
    fn init(account: &mut A, value: V) -> Result<(), ProgramError> {
        Ok(())
    }

    /// Validates a non-init field or an `init_if_needed` field after
    /// either creation or reuse.
    #[inline(always)]
    #[allow(unused_variables)]
    fn check(account: &A, value: V) -> Result<(), ProgramError> {
        Ok(())
    }

    /// Applies `#[account(update(my_ns::field = value))]` after account
    /// validation and access control, before the instruction handler runs.
    /// For a field of type `Option<A>`, `Some` passes the inner account as
    /// `&mut A` and `None` skips the hook.
    #[inline(always)]
    #[allow(unused_variables)]
    fn update(account: &mut A, value: V) -> Result<(), ProgramError> {
        Ok(())
    }

    /// Runs after the instruction handler succeeds, during account exit.
    #[inline(always)]
    #[allow(unused_variables)]
    fn exit(account: &mut A, value: V) -> Result<(), ProgramError> {
        Ok(())
    }
}

/// Borrows an address from a constraint value that may be absent.
/// References forward to the underlying value, and `Option<T>` returns
/// `None` when the optional account is absent.
pub trait GetOptionalAddress {
    /// Returns the address if the value supplies one.
    fn get_optional_address(&self) -> Option<&'_ Address>;
}

/// Borrows an address from a value that always has one, such as an
/// [`Address`], an [`AccountView`], or a loaded [`AnchorAccount`].
pub trait GetAddress: GetOptionalAddress {
    /// Returns the same address that [`GetOptionalAddress`] exposes as `Some`.
    fn get_address(&self) -> &'_ Address;
}
impl<T: GetOptionalAddress> GetOptionalAddress for &T {
    #[inline(always)]
    fn get_optional_address(&self) -> Option<&'_ Address> {
        T::get_optional_address(self)
    }
}
impl<T: GetOptionalAddress> GetOptionalAddress for &mut T {
    #[inline(always)]
    fn get_optional_address(&self) -> Option<&'_ Address> {
        T::get_optional_address(self)
    }
}
impl<T: GetOptionalAddress> GetOptionalAddress for Option<T> {
    #[inline(always)]
    fn get_optional_address(&self) -> Option<&'_ Address> {
        T::get_optional_address(self.as_ref()?)
    }
}
impl<T: GetAddress> GetAddress for &T {
    #[inline(always)]
    fn get_address(&self) -> &'_ Address {
        T::get_address(self)
    }
}
impl<T: GetAddress> GetAddress for &mut T {
    #[inline(always)]
    fn get_address(&self) -> &'_ Address {
        T::get_address(self)
    }
}
impl GetOptionalAddress for Address {
    #[inline(always)]
    fn get_optional_address(&self) -> Option<&'_ Address> {
        Some(self)
    }
}
impl GetAddress for Address {
    #[inline(always)]
    fn get_address(&self) -> &'_ Address {
        self
    }
}
impl GetOptionalAddress for AccountView {
    #[inline(always)]
    fn get_optional_address(&self) -> Option<&'_ Address> {
        Some(self.address())
    }
}
impl GetAddress for AccountView {
    #[inline(always)]
    fn get_address(&self) -> &'_ Address {
        self.address()
    }
}

pub struct Nested<T>(pub T);

impl<T> Deref for Nested<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> core::ops::DerefMut for Nested<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

#[doc(hidden)]
impl<T: crate::idl_build::IdlAccountType> crate::idl_build::IdlAccountType for Nested<T> {
    const __IDL_ACCOUNT_ENTRY: Option<&'static str> = T::__IDL_ACCOUNT_ENTRY;
    const __IDL_TYPE_DEF: Option<&'static str> = T::__IDL_TYPE_DEF;
    fn __idl_account_entry() -> Option<&'static str> {
        T::__idl_account_entry()
    }
    fn __idl_type_def() -> Option<&'static str> {
        T::__idl_type_def()
    }
    fn __register_idl_deps(
        accounts: &mut crate::Vec<&'static str>,
        types: &mut crate::Vec<&'static str>,
    ) {
        T::__register_idl_deps(accounts, types);
    }
}
