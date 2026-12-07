import { useEffect, useRef, useState } from "react";
import { fr } from "../i18n/fr";

const t = fr.phoneName;

type Props = {
  defaultName: string;
  onConfirm: (name: string) => void;
  onCancel: () => void;
};

/** « C'est le téléphone de qui ? » : demandé une seule fois par téléphone et par destination. */
export function PhoneNameDialog({ defaultName, onConfirm, onCancel }: Props) {
  const ref = useRef<HTMLDialogElement>(null);
  const [name, setName] = useState(defaultName);

  useEffect(() => {
    const dialog = ref.current;
    if (dialog && !dialog.open) dialog.showModal();
    return () => dialog?.close();
  }, []);

  return (
    <dialog
      ref={ref}
      className="dialog"
      aria-labelledby="phone-name-title"
      onCancel={(e) => {
        e.preventDefault();
        onCancel();
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          onConfirm(name.trim());
        }}
      >
        <h2 id="phone-name-title">{t.title}</h2>
        <p>{t.text}</p>
        <label className="field">
          <span className="field-label">{t.label}</span>
          <input
            autoFocus
            value={name}
            placeholder={t.placeholder}
            maxLength={120}
            onChange={(e) => setName(e.target.value)}
          />
        </label>
        <div className="actions">
          <button type="submit" className="btn btn-primary" disabled={name.trim() === ""}>
            {t.confirm}
          </button>
          <button type="button" className="btn" onClick={onCancel}>
            {t.cancel}
          </button>
        </div>
      </form>
    </dialog>
  );
}
