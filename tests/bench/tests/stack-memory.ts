import path from "path";
import fs from "fs/promises";

import { BenchData, StackMemory, spawn } from "../scripts/utils";

const IDL = require("../target/idl/bench.json");

describe("Stack memory", () => {
  const STACK_CONTENT = [
    "",
    `let stack_limit: [u16; 2048] = [1; 2048];`,
    `msg!("{}", stack_limit[2047]);`,
    "",
  ].join("\n\t\t");

  it("Measure stack memory usage", async () => {
    const libPath = path.join("programs", IDL.metadata.name, "src", "lib.rs");
    const lib = await fs.readFile(libPath, "utf8");
    const indices = [...lib.matchAll(/fn\s[\w\d]+\(/g)]
      .map((match) => match.index)
      .filter(Boolean) as number[];

    let modifiedLib = lib;
    let cumulativeIndex = 0;

    for (const index of indices) {
      const curlyIndex = index + lib.slice(index).indexOf("{");
      const nextLineIndex =
        curlyIndex + lib.slice(curlyIndex).indexOf("\n") + cumulativeIndex;
      modifiedLib =
        modifiedLib.slice(0, nextLineIndex) +
        STACK_CONTENT +
        modifiedLib.slice(nextLineIndex);

      cumulativeIndex += STACK_CONTENT.length;
    }

    let output: string;
    try {
      await fs.writeFile(libPath, modifiedLib);
      const build = spawn("anchor", ["build", "--skip-lint", "--ignore-keys"]);
      if (build.error) throw build.error;
      output = build.output.toString();
    } finally {
      await fs.writeFile(libPath, lib);
    }

    // Platform tools report the frame overflow with different symbol mangling
    // and diagnostic wording depending on the compiler version.
    const matches = output.matchAll(
      /_+global\d+(\w+?)(?:17h[\da-f]+E)?\s+(?:Stack offset of \d+ exceeded max offset of \d+ by (\d+)|overflows the maximum allowed frame space by accessing an offset (\d+)) bytes/g
    );
    const stackMemory: StackMemory = {};
    for (const [, ixName, legacyOverflow, overflow] of matches) {
      stackMemory[ixName] = Number(legacyOverflow ?? overflow);
    }
    if (!Object.keys(stackMemory).length) {
      throw new Error("No stack frame overflows found in the benchmark build");
    }
    const bench = await BenchData.open();
    await bench.update({ stackMemory });
  });
});
