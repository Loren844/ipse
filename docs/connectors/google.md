# Google connector

Keeps your Google calendars and your Google contacts in sync, signed in with Google's own page: no file to export, no secret link, and each event comes with its guests' names and emails.

| | |
| --- | --- |
| Id | `google` |
| Rung (decision 0008) | 1: the Calendar API and the People API are Google's official way to let other apps read them. |
| Modes | `sync` |
| Access | the network, only to `www.googleapis.com`, `people.googleapis.com` and `oauth2.googleapis.com`; one secret, `oauth`, the sign-in's tokens, kept in the system keychain |
| Scopes | `calendar.readonly`, `contacts.readonly`, and `openid email` to name the account: read only |
| Config | `account` (the account's email), `collections` (the calendars and the address book chosen) |
| Sync | every 15 minutes by default |
| Category | `agenda` for events, `people` for contacts |
| Kinds | `calendar.event`, `contact.card`: the same records as the [calendar](calendar.md) and [contacts](contacts.md) connectors |

Read only: Ipse never writes to Google.

## Connecting an account

In **Sources → Google → Sign in with Google**. Google's page opens in your browser: you choose the account and agree to let Ipse read your calendars and contacts. The browser then comes back to Ipse on this computer only (`http://127.0.0.1` and a port the system picks), Ipse keeps the tokens in the system keychain, and lists your calendars and your address book: tick what to follow. On the command line: `ipse google add --vault ~/Ipse`, which follows everything found; `ipse google list` and `ipse google remove google-2`.

The sign-in is OAuth 2.0 for installed apps: an authorization code with PKCE (`S256`) and a random state, both checked. Ipse never sees your password. Signing in again to an account already connected renews its tokens.

Connecting needs the computer Ipse runs on: with `ipse serve` on another machine, the Google card says so.

## Disconnecting

**Stop following** in Sources, or `ipse google remove`: Ipse asks Google to revoke its access, then forgets the tokens. The events and contacts stay in your memory. You can also remove Ipse at [myaccount.google.com/connections](https://myaccount.google.com/connections); the next sync then asks you to connect again (`auth`).

## Syncing

Like the [CalDAV connector](dav.md#syncing): the first session only lists the calendars (`calendarList`) and the address book; nothing is read before you choose.

- **Events** are listed as Google keeps them (`singleEvents=false`): a repeating event once, with its `RRULE`, and each occurrence moved or cancelled on its own (`recurringEventId`, `originalStartTime`), then read by the calendar code as an iCalendar file is, occurrences expanded from one year back to 90 days ahead.
- **Contacts** come from the People API (`people/me/connections`).
- Each list ends with a `nextSyncToken`, kept in the cursor: the next session asks only what changed. When something was removed (an event deleted, a contact deleted), a repeating event changed, or Google no longer knows the token (`410`, or `400` for contacts), every chosen collection is read whole and the session ends with `done.complete`, so that the core removes what Google no longer holds. The first session of each day also reads everything, as the CalDAV connector does.
- An access token lasts an hour: each session uses the one kept while it lasts, else asks a new one with the refresh token.

## Records

Each event and contact is written as iCalendar or vCard ([compose](../../crates/ipse/src/connectors/cloud/compose.rs)) and read by the [calendar](calendar.md#records) and [contacts](contacts.md) code: an event's `external_id` is its `iCalUID`, the same as in a Google `.ics` export, so an event already imported from a file is found again, not doubled (decision 0011). A contact's `external_id` is its People API resource name (`people/c…`).

| Google | iCalendar or vCard |
| --- | --- |
| `start`, `end` with `timeZone` | `DTSTART;TZID=…`, `DTEND;TZID=…`; a `date` is a whole day |
| `recurrence` | its lines as written (`RRULE`, `EXDATE`, `RDATE`) |
| `originalStartTime` | `RECURRENCE-ID` |
| `organizer`, `attendees` (rooms left out) | `ORGANIZER`, `ATTENDEE` with `PARTSTAT` |
| `names`, `nicknames`, `emailAddresses`, `phoneNumbers`, `addresses`, `birthdays`, `organizations`, `biographies` | `FN` and `N`, `NICKNAME`, `EMAIL`, `TEL`, `ADR`, `BDAY`, `ORG` and `TITLE`, `NOTE` |

## Failures

In the person's language, never quoting a token:

| What | Code |
| --- | --- |
| Google cannot be reached, or answers 5xx | `unavailable`, tried again with the backoff |
| 429 | `rate_limited`, with `Retry-After` |
| 401, 403, or the refresh token refused | `auth`: connect the account again |
| An answer that cannot be read | `internal` |

## Ipse's app at Google (for maintainers)

Signing in needs Ipse's app at Google. Its identifiers are not secret (Google ships the "client secret" of a desktop app in every copy, and says so); a build reads them from `IPSE_GOOGLE_CLIENT_ID` and `IPSE_GOOGLE_CLIENT_SECRET` when Ipse runs, else when it was built (the release workflow passes the repository variables of the same names). A build without them shows no Google card.

1. In the [Google Cloud console](https://console.cloud.google.com/), create a project, then enable the **Google Calendar API** and the **People API**.
2. **Google Auth Platform → Branding**: the app's name (Ipse), its support email, its home page and privacy policy, and the authorized domain of that page.
3. **Audience**: External. **Data access**: the scopes `openid`, `email`, `.../auth/calendar.readonly` and `.../auth/contacts.readonly`.
4. **Clients → Create client → Desktop app**. Its identifier and secret go to the repository variables `IPSE_GOOGLE_CLIENT_ID` and `IPSE_GOOGLE_CLIENT_SECRET`. A desktop client accepts `http://127.0.0.1` on any port without listing it.
5. Until verification, the app is in testing: only the test users listed in **Audience** (up to 100) can sign in, and their access lasts 7 days. `calendar.readonly` and `contacts.readonly` are sensitive scopes: **Publish app**, then ask for verification, with a video of the sign-in and the use of each scope. It takes from a few days to several weeks: start it early.
