import test from "node:test";
import assert from "node:assert/strict";
import { I18N_DICTIONARIES, translate } from "../src/i18n/core.ts";

test("zh-CN and en dictionaries have identical keysets and non-empty values", () => {
  const zhKeys = Object.keys(I18N_DICTIONARIES["zh-CN"]).sort();
  const enKeys = Object.keys(I18N_DICTIONARIES.en).sort();
  assert.deepEqual(enKeys, zhKeys);

  for (const key of zhKeys) {
    assert.ok(I18N_DICTIONARIES["zh-CN"][key].trim().length > 0, `Empty zh-CN key: ${key}`);
    assert.ok(I18N_DICTIONARIES.en[key].trim().length > 0, `Empty en key: ${key}`);
  }
});

test("translate interpolates parameters across locales cleanly", () => {
  assert.equal(
    translate("zh-CN", "app.updateBanner", { version: "0.8.0" }),
    "🚀 发现新版本 0.8.0",
  );
  assert.equal(
    translate("en", "app.updateBanner", { version: "0.8.0" }),
    "🚀 New release available: 0.8.0",
  );
});
