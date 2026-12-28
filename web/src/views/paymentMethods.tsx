import type { Account } from "../contract";

export const accountMethod = (id: number) => `account:${id}`;

export function accountOfMethod(value: string) {
  return value.startsWith("account:") ? Number(value.slice("account:".length)) : null;
}

export function BankOptions({ accounts, keep = null }: { accounts: Account[]; keep?: number | null }) {
  if (!accounts.length && keep === null) return null;
  return (
    <optgroup label="Cuentas bancarias">
      {accounts.map(a => (
        <option key={a.id} value={accountMethod(a.id)}>
          {a.name}
          {a.closed ? " (cerrada)" : ""}
        </option>
      ))}
      {keep !== null && !accounts.some(a => a.id === keep) && (
        <option value={accountMethod(keep)}>Cuenta del pago</option>
      )}
    </optgroup>
  );
}
