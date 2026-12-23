// Shared contract, v1. See docs/contract.md. Money: whole cents, always positive; `kind` gives the sign.
export type Category = "casa" | "comida" | "transporte" | "ocio" | "compras" | "salud" | "viajes" | "otros";
export type Kind = "purchase" | "refund" | "settlement" | "transfer";
export type Source = "manual" | "wallet" | "notification" | "email" | "subs" | "other";
export type Issue = "duplicate" | "amount" | "fx" | "card" | "share" | "category";
export type Excluded = "untracked_card" | "person";

export interface Receipt { source: Source; by: "person" | "iphone" | "dot" | "fino"; received_at: string; text: string }
export interface Payment {
  id: number;
  /** Madrid local time, `2026-12-22T09:14:00`, or only the date when the time is unknown. */
  occurred_at: string;
  merchant: string;
  kind: Kind;
  /** Original amount and currency. Null when unreadable. */
  amount_cents: number | null;
  currency: string;
  eur_cents: number | null;
  /** The person's part in euros when shared; null when it is all theirs. */
  mine_cents: number | null;
  card_last4: string | null;
  category: Category | null;
  proposal: { category: Category; by: "dot" | "fino" } | null;
  note: string;
  counts: boolean;
  excluded: Excluded | null;
  issues: Issue[];
  /** The payment this one may repeat, when `duplicate` is open. */
  duplicate_of: { id: number; occurred_at: string; merchant: string; eur_cents: number | null; sources: Source[] } | null;
  receipts: Receipt[];
}
export interface Plan {
  /** Null until the person sets it: show setup, never a made-up figure. */
  salary_cents: number | null;
  /** Salary split. What is left is the personal allowance. */
  allocations: { name: string; cents: number; kind: "joint" | "savings" | "other" }[];
  caps: Partial<Record<Category, number>>;
}
export interface Month {
  month: string;
  today: string;
  plan: Plan;
  /** Month whose saved plan applies here; null when there is none. */
  plan_from: string | null;
  /** salary − allocations; null without salary. May be negative. */
  allowance_cents: number | null;
  spent_cents: number;
  /** allowance − spent: the main number. */
  left_cents: number | null;
  pockets: { category: Category | null; spent_cents: number; cap_cents: number | null; count: number }[];
  payments: Payment[];
  /** Open issues in every month, not only this one. */
  review_count: number;
  /** Known euros of this month still waiting for a decision, so not counted. */
  uncounted_cents: number;
  password: boolean;
}
export interface HistoryMonth {
  month: string;
  allowance_cents: number | null;
  spent_cents: number;
  by_category: Partial<Record<Category | "none", number>>;
}
export interface PaymentEdit {
  occurred_at: string;
  merchant: string;
  kind: Kind;
  amount_cents: number;
  currency: string;
  eur_cents: number | null;
  mine_cents: number | null;
  card_last4: string | null;
  category: Category | null;
  note: string;
  /** Remember the category for this merchant. */
  remember: boolean;
}
export type Resolution =
  | { issue: "duplicate"; action: "same" | "different" }
  | { issue: "category"; category: Category; remember: boolean }
  | { issue: "amount"; amount_cents: number; currency: string; eur_cents: number | null }
  | { issue: "fx"; eur_cents: number }
  | { issue: "card"; card_last4: string | null }
  | { issue: "share"; mine_cents: number | null }
  | { issue: Issue; action: "not_mine" };
export interface Card { last4: string; name: string; type: "debit" | "credit" }
export interface Settings {
  cards: Card[];
  rules: { id: number; merchant: string; category: Category }[];
  password: boolean;
}
