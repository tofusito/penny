// Shared contract, v14. See docs/contract.md. Money: whole cents, always positive; `kind` gives the sign.
export type Category =
  | "casa"
  | "super"
  | "fuera"
  | "tomar"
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
/** The payroll calculator. It moves no balance until the person says it has arrived. */
export interface PayrollPart {
  name: string;
  cents: number | null;
  /** The money account of theirs where it goes. Null: it leaves, such as a mortgage. */
  account_id: number | null;
  /** The last month that has it, `2027-02`. Later months do not propose it. */
  until: string | null;
}
export interface Payroll {
  received_cents: number | null;
  parts: PayrollPart[];
}
/** The pay has arrived: what is left goes to `account_id`, and each part with an account to its own. */
export interface Payday {
  /** Madrid local time, or only the date when the person chose an earlier day. */
  at: string;
  account_id: number;
}
export interface PaydayEdit {
  account_id: number;
  /** A past day, `2026-12-22`, or null for right now. */
  on: string | null;
}
export interface PayrollMonth extends Payroll {
  /** False: nothing is saved for this month and what comes is a proposal. */
  saved: boolean;
  /** The month a proposal takes its parts from. */
  from: string | null;
  /** Null until the person says it has arrived. */
  payday: Payday | null;
  /** The account to offer: the one of the last payday, else the first open day to day one. */
  suggested_account_id: number | null;
  /** Every saved month, newest first. */
  months: { month: string; received_cents: number | null; left_cents: number | null; paid: boolean }[];
}
/** Something the person probably has to write down by now. `key` dismisses it. */
export type Due =
  | { key: string; kind: "payday"; month: string }
  | { key: string; kind: "bill"; month: string; last4: string; name: string };
export interface PersonalMonth {
  account_id: number;
  income_cents: number;
  income_payment_ids: number[];
  /** Personal budget including extra income, or null until there is a base budget. */
  budget_cents: number | null;
  spent_cents: number;
  left_cents: number | null;
  previous_cents: number | null;
  bills_spent_cents: number | null;
  bills_budget_cents: number;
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
  /** Absent on older servers; null when the personal account cannot be identified. */
  personal?: PersonalMonth | null;
  pockets: { category: Category | null; spent_cents: number; cap_cents: number | null; count: number }[];
  payments: Payment[];
  /** Open issues in every month, not only this one. */
  review_count: number;
  /** Known euros of this month still waiting for a decision, so not counted. */
  uncounted_cents: number;
  /** Only in the current month; empty in any other. */
  due: Due[];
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
  /** For money that comes in, or a purchase charged directly to an account. */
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
  | { issue: "card"; account_id: number }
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
  aliases?: string[];
  archived?: boolean;
}
export interface DirectDebit {
  id: number;
  account_id: number;
  merchant: string;
  category: Category;
  day: number;
  cents: number | null;
  automatic: boolean;
  active: boolean;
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
    /** True when payments, transfers or a payday after the reading are already in it. */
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
  /** The last 20, newest first. */
  transfers: Transfer[];
  /** Savings without a goal. */
  free_cents: number;
  /** What the savings lack to cover the goals. */
  short_cents: number;
  /** Day to day plus free savings: neither bills, nor goals, nor emergency. */
  available_cents: number;
}
/** Between two money accounts of the person. Never spending nor income. */
export interface TransferNew {
  /** Made once by the client, so that a retry is the same transfer. */
  key: string;
  from_account_id: number;
  to_account_id: number;
  cents: number;
  /** A past day, or null for right now. */
  on: string | null;
}
export interface Transfer {
  id: number;
  from_account_id: number;
  to_account_id: number;
  cents: number;
  at: string;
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

/** The house: shared bills, apart from every other figure. */
export type HouseKey =
  | "mortgage"
  | "food"
  | "instalments"
  | "community"
  | "power"
  | "gas"
  | "internet"
  | "gym"
  | "water"
  | "insurance"
  | "property_tax"
  | "waste";
export interface HousePotEdit {
  name: string;
  /** What arrives by itself every month. */
  monthly_cents: number;
  /** 1 to 28. */
  day: number;
}
export interface HousePotNew extends HousePotEdit {
  /** What it holds now. */
  cents: number;
}
export interface HousePot extends HousePotNew {
  id: number;
}
export interface HouseItem {
  key: HouseKey;
  pot_id: number | null;
  every: 1 | 2 | 3 | 6 | 12;
  /** The bill is for consumption this many months earlier. */
  lag_months: number;
}
/** Notes itself when each month begins. */
export interface HouseFixed {
  key: HouseKey;
  cents: number;
}
export interface HouseBill {
  key: HouseKey;
  /** YYYY-MM, when it was charged. */
  month: string;
  cents: number;
}
export interface House {
  today: string;
  /** In the order they were made. */
  pots: HousePot[];
  /** The sum of the pots. */
  total_cents: number;
  /** All twelve, always in the same order. */
  items: HouseItem[];
  /** Only what is fixed, in the order of the items. */
  fixed: HouseFixed[];
  /** Oldest month first. */
  bills: HouseBill[];
}
