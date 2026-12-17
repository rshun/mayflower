import type { UiLocale } from "@/types/workbench";
import { zhCN } from "./zh-CN.ts";
import { en } from "./en.ts";

export type I18nKey = keyof typeof zhCN;

export const I18N_DICTIONARIES: Record<UiLocale, Record<I18nKey, string>> = {
  "zh-CN": zhCN,
  en,
};

export function translate(
  locale: UiLocale,
  key: I18nKey,
  params?: Record<string, string | number>,
): string {
  const dict = I18N_DICTIONARIES[locale] ?? zhCN;
  let text = dict[key] ?? zhCN[key] ?? key;
  if (params) {
    for (const [k, v] of Object.entries(params)) {
      text = text.replaceAll(`{${k}}`, String(v));
    }
  }
  return text;
}
