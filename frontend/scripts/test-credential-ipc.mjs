import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";
import ts from "typescript";

const source = readFileSync(new URL("../src/lib/ipc.ts", import.meta.url), "utf8");
for (const dev of [true, false]) {
  test(`credential IPC keeps payloads out of diagnostics (dev=${dev})`, async () => {
    const records = [];
    const token = "dummy-secret";
    const compiled = ts.transpileModule(source.replaceAll("import.meta.env.DEV", String(dev)), {
      compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    }).outputText;
    const exports = {};
    const mocks = {
      "@tauri-apps/api/core": {
        async invoke(name, args) {
          if (name === "passage_record_ipc") {
            records.push(...args.batch);
            return;
          }
          assert.equal(name, "set_ai_key");
          assert.equal(args.key, token);
          if (args.fail) throw new Error(token);
          return { hint: token };
        },
      },
      "@tauri-apps/api/event": { listen() {} },
      "@tauri-apps/api/webview": { getCurrentWebview: () => ({ label: "test" }) },
      "./performance": { recordIpc() {} },
    };
    runInNewContext(compiled, { exports, require: (name) => mocks[name] });
    const result = await exports.invoke("set_ai_key", { key: token });
    assert.equal(result.hint, token);
    await assert.rejects(exports.invoke("set_ai_key", { key: token, fail: true }), /dummy-secret/);
    assert.deepEqual(records.map((entry) => entry.ok), dev ? [true, false] : []);
    assert.ok(!JSON.stringify(records).includes(token));
  });
}
