import { createContext, useCallback, useContext, useMemo, type ReactNode } from "react";
import enMessages from "./en.json";
import esMessages from "./es.json";
import type { UiLanguage } from "../types";

export type { UiLanguage } from "../types";

type MessageTree = Record<string, unknown>;

const DICTIONARIES: Record<UiLanguage, MessageTree> = {
  en: enMessages as MessageTree,
  es: esMessages as MessageTree,
};

function lookupKey(tree: MessageTree, key: string): string | null {
  const parts = key.split(".");
  let current: unknown = tree;
  for (const part of parts) {
    if (!current || typeof current !== "object" || !(part in current)) {
      return null;
    }
    current = (current as Record<string, unknown>)[part];
  }
  return typeof current === "string" ? current : null;
}

export function t(
  key: string,
  vars?: Record<string, string | number>,
  language: UiLanguage = "en"
): string {
  const template =
    lookupKey(DICTIONARIES[language], key) ??
    lookupKey(DICTIONARIES.en, key) ??
    key;
  if (!vars) {
    return template;
  }
  return template.replace(/\{(\w+)\}/g, (_match, token: string) =>
    token in vars ? String(vars[token]) : `{${token}}`
  );
}

interface I18nContextValue {
  language: UiLanguage;
  setLanguage: (lang: UiLanguage) => void;
  t: (key: string, vars?: Record<string, string | number>) => string;
}

const I18nContext = createContext<I18nContextValue>({
  language: "en",
  setLanguage: () => {},
  t: (key, vars) => t(key, vars, "en"),
});

interface I18nProviderProps {
  language: UiLanguage;
  onChangeLanguage: (lang: UiLanguage) => void;
  children: ReactNode;
}

export function I18nProvider({
  language,
  onChangeLanguage,
  children,
}: I18nProviderProps) {
  const translate = useCallback(
    (key: string, vars?: Record<string, string | number>) => t(key, vars, language),
    [language]
  );

  const value = useMemo<I18nContextValue>(
    () => ({
      language,
      setLanguage: onChangeLanguage,
      t: translate,
    }),
    [language, onChangeLanguage, translate]
  );

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nContextValue {
  return useContext(I18nContext);
}
