// Shared contract, v10. See docs/contract.md. Money: whole cents, always positive; `kind` gives the sign.
export type Category =
  | "casa"
  | "super"
  | "fuera"
  | "transporte"
  | "moto"
  | "suscripciones"
  | "ocio"
  | "compras"
  | "ropa"
  | "tecnologia"
  | "salud"
  | "deporte"
  | "cuidado"
  | "regalos"
  | "formacion"
  | "mascota"
  | "seguros"
  | "viajes"
  | "credito"
  | "otros";
/** `payback`: somebody pays their part of a purchase, which then counts less. `income`: a sale, a present; apart from the spending. */
export type Kind = "purchase" | "refund" | "settlement" | "transfer" | "payback" | "income";
export type Source = "manual" | "wallet" | "notification" | "email" | "subs" | "other";
export type Issue = "duplicate" | "amount" | "fx" | "card" | "share" | "purchase" | "category";
export type Excluded = "untracked_card" | "person";

export interface Receipt {
  source: Source;
  by: "person" | "iphone" | "dot" | "fino";
  received_at: string;
  text: string;
}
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
  /** What others have paid back of this purchase. */
  back_cents: number;
  /** What this one counts as, once their parts are off. Null without euros. */
  own_cents: number | null;
  /** The purchase this payback belongs to. */
  purchase: { id: number; occurred_at: string; merchant: string; eur_cents: number | null } | null;
  /** The account the money went into, when the person said so. */
  account_id: number | null;
  card_last4: string | null;
  category: Category | null;
  proposal: { category: Category; by: "dot" | "fino" } | null;
  note: string;
  counts: boolean;
  /** Left out because its card counts by the monthly bill. */
  on_bill: boolean;
  excluded: Excluded | null;
  issues: Issue[];
  /** The payment this one may repeat, when `duplicate` is open. */
  duplicate_of: {
    id: number;
    occurred_at: string;
    merchant: string;
    eur_cents: number | null;
    sources: Source[];
  } | null;
  receipts: Receipt[];
}
export interface Plan {
  /** Null until the person sets it: show no figure, never a made-up one. */
  salary_cents: number | null;
  /** Salary split. What is left is the personal allowance. */
  allocations: { name: string; cents: number; kind: "joint" | "savings" | "other" }[];
  caps: Partial<Record<Category, number>>;
}
/** The payroll calculator. Nothing else reads it. */
export interface Payroll {
  received_cents: number | null;
  parts: { name: string; cents: number | null }[];
}
export interface PayrollMonth extends Payroll {
  /** False: nothing is saved for this month and what comes is a proposal. */
  saved: boolean;
  /** The month a proposal takes its parts from. */
  from: string | null;
  /** Every saved month, newest first. */
  months: { month: string; received_cents: number | null; left_cents: number | null }[];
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
  /** Sales, presents and the like. Neither the salary nor paybacks. */
  income_cents: number;
  /** Spent the month before: by the same day while this month is under way, all of it afterwards. Null when nothing counted then. */
  previous_cents: number | null;
  /** allowance − spent + income. */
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
export interface Merchant {
  merchant: string;
  spent_cents: number;
  count: number;
}
/** A calendar year up to the current month. Averages use whole months only, from the first one with payments; null without any. */
export interface Year {
  year: number;
  today: string;
  /** The earliest year with payments. */
  first_year: number;
  spent_cents: number;
  count: number;
  average_cents: number | null;
  months: { month: string; spent_cents: number; by_category: Partial<Record<Category | "none", number>> }[];
  /** Most spent first, as their shops. */
  categories: {
    category: Category | null;
    spent_cents: number;
    count: number;
    average_cents: number | null;
    merchants: Merchant[];
  }[];
  merchants: Merchant[];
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
  /** Only with `payback`, which needs it. */
  purchase_id: number | null;
  /** Only for money that comes in without a card. */
  account_id: number | null;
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
  /** Null: it belongs to no purchase, so it is income. */
  | { issue: "purchase"; purchase_id: number | null }
  | { issue: Issue; action: "not_mine" };
export interface Card {
  last4: string;
  name: string;
  type: "debit" | "credit";
  account_id: number | null;
  /** Credit only: its monthly bill counts, instead of each purchase. */
  by_bill: boolean;
  /** Already chosen in a new payment and in review. On no card: cash. */
  default: boolean;
}
export interface Settings {
  cards: Card[];
  rules: { id: number; merchant: string; category: Category }[];
  password: boolean;
}

/** What an account is for. `reserve` is put aside for the bills; `bills` is where they are charged. */
export type Group = "daily" | "savings" | "reserve" | "bills" | "emergency" | "investment";
export interface Account {
  id: number;
  name: string;
  group: Group;
  /** Negative when overdrawn. */
  value_cents: number;
  closed: boolean;
  /** Only money accounts. */
  money: {
    /** True when payments after the reading are already taken off. */
    estimated: boolean;
    reading: { cents: number; at: string; by: "person" | "fino" };
    can_undo: boolean;
  } | null;
  /** Only investments. */
  investment: {
    quote: string;
    /** Decimal text, up to 6 places, such as `3.5`. Null until the first price. */
    units: string | null;
    units_estimated: boolean;
    /** Decimal text in euros. Null until the first price. */
    price: string | null;
    price_date: string | null;
    price_state: "ok" | "waiting" | "stale" | "check";
    /** The price waiting for an answer, only with `check`. */
    new_price: string | null;
    start_cents: number;
    added_cents: number;
    market_cents: number;
  } | null;
}
export interface NetWorth {
  today: string;
  total_cents: number;
  groups: Record<Group, number>;
  /** Closed ones last. */
  accounts: Account[];
  /** Oldest first. Missing days are gaps, never filled in. */
  history: { date: string; total_cents: number; groups: Record<Group, number> }[];
  goals: Goal[];
  /** Savings without a goal. */
  free_cents: number;
  /** What the savings lack to cover the goals. */
  short_cents: number;
  /** Day to day plus free savings: neither bills, nor goals, nor emergency. */
  available_cents: number;
}
/** A share of the savings, never money of its own. */
export interface GoalEdit {
  name: string;
  saved_cents: number;
  target_cents: number | null;
}
export interface Goal extends GoalEdit {
  id: number;
}
export interface AccountNew {
  name: string;
  group: Group;
  cents: number;
  quote: string | null;
  units: string | null;
}
/** `group` cannot move between money and investment. */
export interface AccountEdit {
  name: string;
  group: Group;
  quote: string | null;
}
export interface UnitsEdit {
  units: string;
  reason: "trade" | "correction" | "split";
}
