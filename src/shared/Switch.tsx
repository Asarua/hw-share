export function Switch({ label, on, disabled, toggle }: {
  label: string; on: boolean; disabled: boolean; toggle: () => void
}) {
  return <button role="switch" aria-label={label} aria-checked={on}
    className="toggle" onClick={toggle} disabled={disabled}><span /></button>
}
