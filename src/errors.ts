import { fr, type ErrorCode } from "./i18n/fr";

/** Erreur renvoyée par le Rust : un code, et un détail réservé aux journaux. */
export type AppError = { code: string; detail: string };

function isAppError(e: unknown): e is AppError {
  return typeof e === "object" && e !== null && typeof (e as AppError).code === "string";
}

/** Texte à montrer : jamais le détail technique. */
export function errorMessage(e: unknown): string {
  if (isAppError(e) && e.code in fr.errors) return fr.errors[e.code as ErrorCode];
  if (isAppError(e) || typeof e === "string") console.error("erreur", e);
  return fr.errors.internal;
}
