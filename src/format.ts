const UNITS = ["o", "Ko", "Mo", "Go", "To"];

/** Taille lisible en français, en base 1024 : « 1,5 Ko », « 38 Go ». */
export function formatBytes(n: number): string {
  let value = Math.max(0, n);
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  let text = unit === 0 || value >= 10 ? String(Math.round(value)) : value.toFixed(1);
  if (unit < UNITS.length - 1 && Number(text) >= 1024) {
    // 1023,96 Ko arrondi donne 1024 Ko : on passe à l'unité suivante.
    text = "1";
    unit++;
  }
  return `${text.replace(/\.0$/, "").replace(".", ",")} ${UNITS[unit]}`;
}

/** Durée approximative : « moins d'une minute », « environ 3 min », « environ 3 h 20 ». */
export function formatDuration(secs: number): string {
  if (secs < 60) return "moins d'une minute";
  const totalMinutes = Math.round(secs / 60);
  if (totalMinutes < 60) return `environ ${totalMinutes} min`;
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (minutes === 0) return `environ ${hours} h`;
  return `environ ${hours} h ${String(minutes).padStart(2, "0")}`;
}
