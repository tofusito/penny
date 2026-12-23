# Record payments from the iPhone

The iPhone sends each payment straight to `POST /ingest` with its own key. That key can only add payments: it cannot read, edit or delete anything.

## What each automation covers

| Automation | Covers | Status |
|---|---|---|
| Wallet transaction | Apple Pay payments in person | Described by third-party guides. Not tested with this app on a real phone |
| Notification (iOS 27) | Possibly online and physical card payments, by reading the bank's notices | **Unverified.** Sources disagree on whether the title can be read, and the wording of the notices is unknown |

Wallet does not trigger on online purchases. Labels can change between iOS versions.

## The request

`POST https://<your-server>/ingest`, header `Authorization: Bearer <APP_IPHONE_KEY>`, JSON body. Every field is optional:

| Field | Value |
|---|---|
| `source` | `wallet` or `notification` |
| `occurred_at` | Current date in ISO 8601 with time. It tells a retry from a second equal payment |
| `amount` | Text as given: `12,50 €` |
| `merchant` | Merchant |
| `card` | Last four digits, or the card name configured in the app |
| `text` | Whole notice, only for `notification` |

The answer is `{"saved":true}`, or `{"saved":false,"ignored":true}` when the payment was made with a card that is not in the settings: it is left out on purpose, so do not send it again. Anything unreadable is stored and waits in "Por revisar".

## Wallet automation

1. Shortcuts > Automation > **+** > **Transaction**. Select your cards and every category.
2. Select **Run Immediately** if it is offered, then create a blank automation.
3. Add **Format Date** with the current date, format ISO 8601, time included.
4. Add **Get Contents of URL**: method POST, the `Authorization` header and a JSON body with `source` = `wallet`, `occurred_at` = the formatted date, and `amount`, `merchant` and `card` from **Shortcut Input** (Amount, Merchant, Card or Pass).

If the phone has no connection, the request fails and nothing is stored. The email or notice for the same payment can still record it.

## Notification automation

1. Shortcuts > Automation > **+** > **Notification**. Select the bank app.
2. Add **Text** with the notification variables that your iOS offers: title, subtitle and message.
3. Add the same **Format Date** and **Get Contents of URL**, with `source` = `notification`, `occurred_at` and `text` = that Text.

Make one real payment first and check the stored text in "Por revisar" before you trust this automation.
