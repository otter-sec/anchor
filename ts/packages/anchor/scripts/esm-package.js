// Marks dist/esm as ES modules. Without it, Node treats those `.js` files as
// CommonJS, since this package's own package.json has no "type".
require("fs").writeFileSync("dist/esm/package.json", '{ "type": "module" }\n');
