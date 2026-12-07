import { Fragment, useEffect, useRef, useState } from "react";
import { api, type RemoteEntry } from "../api";
import { errorMessage } from "../errors";
import { formatBytes } from "../format";
import { fr } from "../i18n/fr";
import { FolderIcon, TypeIcon } from "../icons";
import { fileIcon, isPreviewable, rootsFor, thumbQueue, trail } from "../state/browse";

const t = fr.browse;

// Partagés par tout l'écran : deux aperçus demandés à la fois, et ceux déjà reçus.
const previews = thumbQueue(2);
const previewCache = new Map<string, string>();

type Props = {
  serial: string;
  sdCards: string[];
  path: string;
  onNavigate: (path: string) => void;
  selected: ReadonlyMap<string, RemoteEntry>;
  onSelect: (entries: RemoteEntry[], on: boolean) => void;
  onClear: () => void;
  onCopy: () => void;
  onBack: () => void;
  /** Préparation de la copie en cours. */
  busy?: boolean;
  error?: string | null;
};

/** Aperçu demandé seulement quand l'image arrive à l'écran ; retiré de la file si elle en sort avant. */
function Preview({ serial, entry }: { serial: string; entry: RemoteEntry }) {
  const key = `${serial}|${entry.path}|${entry.size}|${entry.mtime}`;
  const [src, setSrc] = useState(() => previewCache.get(key) ?? null);
  const [failed, setFailed] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const el = ref.current;
    if (src || failed || !el) return;
    let alive = true;
    let cancel: (() => boolean) | null = null;
    const observer = new IntersectionObserver(
      ([e]) => {
        if (e.isIntersecting && !cancel) {
          cancel = previews.add(() =>
            api.getThumbnail(serial, entry).then(
              (url) => {
                previewCache.set(key, url);
                if (alive) setSrc(url);
              },
              () => alive && setFailed(true),
            ),
          );
        } else if (!e.isIntersecting && cancel?.()) {
          cancel = null;
        }
      },
      { rootMargin: "200px 0px" },
    );
    observer.observe(el);
    return () => {
      alive = false;
      observer.disconnect();
      cancel?.();
    };
  }, [serial, key, src, failed]); // `key` résume `entry`.

  return (
    <span className="tile-art" ref={ref}>
      {src ? <img src={src} alt="" /> : <TypeIcon kind="image" className="tile-icon" />}
    </span>
  );
}

/** Le nom, coupable après « _ », « - » ou une espace plutôt qu'au milieu d'un mot. */
function BreakableName({ name }: { name: string }) {
  const parts = name.split(/(?<=[_\- ])/);
  return (
    <span className="tile-name">
      {parts.map((part, i) => (
        <Fragment key={i}>
          {i > 0 && <wbr />}
          {part}
        </Fragment>
      ))}
    </span>
  );
}

function Tile({
  serial,
  entry,
  checked,
  covered,
  onOpen,
  onToggle,
}: {
  serial: string;
  entry: RemoteEntry;
  checked: boolean;
  covered: boolean;
  onOpen: () => void;
  onToggle: () => void;
}) {
  const box = (
    <input
      type="checkbox"
      className="tile-check"
      checked={checked || covered}
      disabled={covered}
      title={covered ? t.inChosenFolder : undefined}
      aria-label={t.choose(entry.name)}
      onChange={onToggle}
    />
  );
  const name = <BreakableName name={entry.name} />;
  const className = `tile${checked || covered ? " is-selected" : ""}`;

  if (entry.kind === "dir")
    return (
      <li className={className}>
        <button type="button" className="tile-main" aria-label={t.open(entry.name)} onClick={onOpen}>
          <span className="tile-art">
            <FolderIcon className="tile-folder" />
          </span>
          {name}
        </button>
        {box}
      </li>
    );

  return (
    <li className={className}>
      <label className="tile-main">
        {isPreviewable(entry.name) ? (
          <Preview serial={serial} entry={entry} />
        ) : (
          <span className="tile-art">
            <TypeIcon kind={fileIcon(entry.name)} className="tile-icon" />
          </span>
        )}
        {name}
        <span className="tile-size">{formatBytes(entry.size)}</span>
        {box}
      </label>
    </li>
  );
}

export function BrowseScreen({
  serial,
  sdCards,
  path,
  onNavigate,
  selected,
  onSelect,
  onClear,
  onCopy,
  onBack,
  busy = false,
  error = null,
}: Props) {
  const [listing, setListing] = useState<{ path: string; entries: RemoteEntry[] } | null>(null);
  const [listError, setListError] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setListError(null);
    window.scrollTo(0, 0);
    api.listDir(serial, path).then(
      (entries) => alive && setListing({ path, entries }),
      (e) => alive && setListError(errorMessage(e)),
    );
    return () => {
      alive = false;
    };
  }, [serial, path]);

  const roots = rootsFor(sdCards);
  const crumbs = trail(path, roots);
  const entries = listing?.path === path ? listing.entries : null;
  // Ce dossier, ou un dossier au-dessus, est déjà choisi : tout ce qu'il contient le sera aussi.
  const coveredHere = [...selected.keys()].some((p) => path === p || path.startsWith(`${p}/`));
  const allHere = entries !== null && entries.length > 0 && entries.every((e) => selected.has(e.path));
  const count = selected.size;

  return (
    <main className="screen screen-wide browse">
      <div className="browse-head">
        <div>
          <h1>{t.title}</h1>
          <p className="muted">{t.intro}</p>
        </div>
        <button type="button" className="link" onClick={onBack}>
          {t.back}
        </button>
      </div>

      {roots.length > 1 && (
        <nav className="places" aria-label={t.places}>
          {roots.map((r) => {
            const current = crumbs[0].path === r.path;
            return (
              <button
                key={r.path}
                type="button"
                className={`place${current ? " is-current" : ""}`}
                aria-current={current ? "true" : undefined}
                onClick={() => onNavigate(r.path)}
              >
                {r.label}
              </button>
            );
          })}
        </nav>
      )}

      <div className="browse-bar">
        <nav aria-label={t.breadcrumb}>
          <ol className="crumbs">
            {crumbs.map((c, i) => (
              <li key={c.path}>
                {i < crumbs.length - 1 ? (
                  <button type="button" className="link" onClick={() => onNavigate(c.path)}>
                    {c.label}
                  </button>
                ) : (
                  <span aria-current="location">{c.label}</span>
                )}
              </li>
            ))}
          </ol>
        </nav>
        {entries && entries.length > 0 && !coveredHere && (
          <button type="button" className="link browse-all" onClick={() => onSelect(entries, !allHere)}>
            {allHere ? t.removeAll : t.chooseAll}
          </button>
        )}
      </div>

      {listError ? (
        <p className="error" role="alert">
          {listError}
        </p>
      ) : entries === null ? (
        <p className="status muted">
          <span className="spinner" aria-hidden="true" /> {t.loading}
        </p>
      ) : entries.length === 0 ? (
        <p className="muted browse-empty">{t.empty}</p>
      ) : (
        <ul className="tiles">
          {entries.map((e) => (
            <Tile
              key={e.path}
              serial={serial}
              entry={e}
              checked={selected.has(e.path)}
              covered={coveredHere}
              onOpen={() => onNavigate(e.path)}
              onToggle={() => onSelect([e], !selected.has(e.path))}
            />
          ))}
        </ul>
      )}

      <div className="browse-footer">
        <div className="browse-footer-inner">
          <p className="browse-count" aria-live="polite">
            {t.selected(count)}
            {count > 0 && (
              <button type="button" className="link browse-clear" onClick={onClear}>
                {t.clear}
              </button>
            )}
          </p>
          <button type="button" className="btn btn-primary" disabled={count === 0 || busy} onClick={onCopy}>
            {busy ? (
              <span className="status">
                <span className="spinner" aria-hidden="true" /> {fr.destination.preparing}
              </span>
            ) : (
              t.copy
            )}
          </button>
        </div>
        {error && (
          <p className="error" role="alert">
            {error}
          </p>
        )}
      </div>
    </main>
  );
}
