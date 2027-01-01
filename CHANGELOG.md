# Changelog

Penny is in beta. Earlier tags from v1.0.0 through v1.3.0 also refer to beta builds. Their original names still work.

## Unreleased

- The year is a tab next to Month, Categories and Payments. The phone bar keeps two places on each side of the add button.
- Deleting a purchase that somebody paid back asks what to do with that money: delete it too, or leave it in review for another purchase. Undo brings back both.
- While editing a purchase, "Me pagan su parte" adds the money to it instead of turning the purchase into money received.

Database format: 5, unchanged.

## 1.7.0-beta - 2026-12-25

- The house shows next month before it begins: its fixed bills, and what the monthly money of each account leaves after them. It is a forecast. Nothing is noted or taken from a balance until the month begins.
- The fixed bills can also be changed there.

Database format: 5, unchanged.

## 1.6.0-beta - 2026-12-25

- House bills that never change note themselves when each month begins and come out of their account. Set the amounts in Settings; they count from next month.
- One month can still be different: change or remove that bill in the house and it stays that way.

Database format: 5, with one new table that 1.5.0-beta ignores.

## 1.5.0-beta - 2026-12-25

- The house, a new section for the money of a shared home: a drawing where every bill is a room that lights up once you note it. Noting is never mandatory.
- House accounts take in their monthly money on its day and go down with each bill noted. If one does not match the bank, write its real balance.
- Trends compare each bill with the previous one, month by month, and show when each one arrives.
- The house is apart from everything else: it changes no month, payroll or savings, and no assistant can read it.
- Escape closes only the sheet on top when one is opened from another.

Database format: 5, with three new tables that 1.4.0-beta ignores.

## 1.4.0-beta - 2026-12-25

- Say that your payroll has arrived and every part goes into the balance of the account you chose for it, with the rest in the account where it was paid. Undo it at any time.
- Write down a transfer between two of your accounts. It is never spending or income.
- A payroll part can have a last month. Later months no longer propose it.
- The month reminds you when the payroll or a credit card bill is probably due. Each reminder can be dismissed.
- FINO can record your part of a shared purchase.

Database format: 5, with three new tables that 1.3.0-beta ignores. Copy the database before you upgrade: if you go back to 1.3.0-beta and save a payroll there, that payroll loses its accounts and last months.

## 1.3.0-beta - 2026-12-25

- The month shows how many payments need review. Accept a suggested category once or save it for future payments at that shop. Focus moves to the next question.
- GitHub now marks every release as a prerelease. The existing tags and download links are unchanged.
- Two separate charges of the same amount in one email now stay separate when the first reading missed the amount. Previously recorded payments are unchanged.

## 1.3.0 - 2026-12-25

- Choose your default card in Settings, or none for cash. It is already chosen when you write a payment down and in the review list, where a notice that does not say its card takes one tap. Until you choose, it is the first card, as before.
- Cash can be chosen in review, and payments without a card say so.
- The card shows in the new payment form without opening the details.

Database format: 5, with one new table that 1.2.0 ignores.

## 1.2.0 - 2026-12-25

- The payroll calculator has its own page, with one payroll per month. It saves itself, earlier months stay as you left them, and a new month starts from the parts of the last one. On the phone it opens from the month; on a computer, from the side menu.
- Writing what came in deals it out: every part goes to its row and what is left goes into the wallet.
- The calculator is no longer in Settings. What it held in 1.1.0 becomes the payroll of the month in which you upgrade.

Database format: 5, with one new table that 1.1.0 ignores.

## 1.1.0 - 2026-12-25

- Payroll calculator in Settings: what came in, what you set aside for each thing and what is left for your own spending, worked out as you type. It saves itself, starts empty and only adds up: it writes down no payment, moves no balance and no assistant can read it.
- The month no longer asks for a salary. The form for a salary budget now shows only where one was already saved, and keeps working there; caps can be set without a salary.

Database format: 5, with one new table that 1.0.0 ignores.

## 1.0.0 - 2026-12-24

The first numbered version.

- Payments from the iPhone, a mail assistant and a chat assistant. The same purchase told by several counts once, and what is in doubt waits in a review list.
- Refunds, shared payments, money received, credit cards by purchase or by monthly bill.
- Month and year by category and by shop, with an optional salary, split and caps.
- Accounts, investments with daily prices, savings and goals.
- Sign-in with a password or Cloudflare Access, and one key per assistant.
- Daily backups, and a copy before any change of database format.
- A wallet with layers and motion, on the phone and on a computer, light and dark.

Database format: 5.
