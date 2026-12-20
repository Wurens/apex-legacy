import { ru } from "./locales/ru";
import { en } from "./locales/en";
import type { Language } from "./types";
export const dictionaries = { ru, en };
export const bytes = (size: number, language: Language) => {
  const unit =
    size < 1024
      ? "byte"
      : size < 1024 ** 2
        ? "kilobyte"
        : size < 1024 ** 3
          ? "megabyte"
          : "gigabyte";
  const divisor = {
    byte: 1,
    kilobyte: 1024,
    megabyte: 1024 ** 2,
    gigabyte: 1024 ** 3,
  }[unit];
  return new Intl.NumberFormat(language, {
    style: "unit",
    unit,
    maximumFractionDigits: 1,
  }).format(size / divisor);
};
export const date = (value: number, language: Language) =>
  new Intl.DateTimeFormat(language, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(value * 1000);
export function errorMessage(error: unknown, language: Language): string {
  const code =
    typeof error === "object" && error && "code" in error
      ? String(error.code)
      : "io";
  const errors = dictionaries[language].errors;
  return errors[code as keyof typeof errors] ?? errors.io;
}
