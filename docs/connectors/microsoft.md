# Microsoft connector

Keeps the calendars and contacts of a Microsoft account in sync (Outlook.com, Hotmail, Live, Microsoft 365 at work or school), signed in with Microsoft's own page: no file to export, no published calendar, and each event comes with its guests.

| | |
| --- | --- |
| Id | `microsoft` |
| Rung (decision 0008) | 1: Microsoft Graph is Microsoft's official way to let other apps read them. |
| Modes | `sync` |
| Access | the network, only to `graph.microsoft.com` and `login.microsoftonline.com`; one secret, `oauth`, the sign-in's tokens, kept in the system keychain |
| Scopes | `Calendars.Read`, `Contacts.Read`, `offline_access`, and `openid email` to name the account: read only |
| Config | `account` (the account's email), `collections` (the calendars and contact folders chosen) |
| Sync | every 15 minutes by default |
| Category | `agenda` for events, `people` for contacts |
| Kinds | `calendar.event`, `contact.card`: the same records as the [calendar](calendar.md) and [contacts](contacts.md) connectors |

Read only: Ipse never writes to Microsoft.

## Connecting an account

In **Sources → Microsoft → Sign in with Microsoft**: Microsoft's page opens in your browser, you choose the account and agree to let Ipse read your calendars and contacts, and the browser comes back to Ipse on this computer only (`http://127.0.0.1` and a port the system picks). Then tick what to follow among the calendars, the default contact folder and its sub-folders. On the command line: `ipse microsoft add --vault ~/Ipse`, `ipse microsoft list`, `ipse microsoft remove microsoft-2`.

The sign-in is OAuth 2.0 for installed apps, an authorization code with PKCE (`S256`) and a random state. Ipse never sees your password. A work or school account may need its administrator's consent first, as for any app.

## Disconnecting

**Stop following** in Sources, or `ipse microsoft remove`: Ipse forgets the tokens; the events and contacts stay in your memory. Microsoft offers apps no way to revoke their own access, so Ipse tells you where to remove it: [account.live.com/consent/Manage](https://account.live.com/consent/Manage) for a personal account, [myapps.microsoft.com](https://myapps.microsoft.com) for work or school.

## Syncing

Graph gives what changed only for a window of days (`calendarView/delta`): the connector follows the same window as the calendar code, **one year back to 90 days ahead**, from the first session of each day, which reads everything again and moves the window. Contacts come from `contacts/delta`, for the default folder and each folder chosen.

- Each read ends with a `deltaLink`, kept in the cursor as is: the next session follows it for what changed.
- Anything removed (`@removed`, which Graph also sends for an event that left the window), or a `deltaLink` Graph no longer knows (`410`, `syncStateNotFound`), reads every chosen collection whole, and the session ends with `done.complete`, so that the core removes what Microsoft no longer holds.
- Microsoft renews the refresh token at each use: the session hands the new one back to the core (`secret` message, [spec](../spec/connectors.md), section 5.10), which replaces the old one in the keychain.

## Records

Each occurrence of a repeating event comes on its own, with the series' `uid` and its original start, written as an iCalendar `RECURRENCE-ID` in UTC: it gets the same id as from an `.ics` file of the same calendar, so an event already imported is found again, not doubled (decision 0011). The series itself (its rule) is not sent. A whole-day occurrence moved elsewhere has its original day from `originalStart`, the midnight of its time zone given in UTC: the nearest midnight in UTC.

| Graph | iCalendar or vCard |
| --- | --- |
| `uid` (else `iCalUId`) | `UID` |
| `start`, `end` (in UTC), `isAllDay` | `DTSTART`, `DTEND` |
| `originalStart` of an occurrence | `RECURRENCE-ID` |
| `subject`, `location`, `body` (as text) | `SUMMARY`, `LOCATION`, `DESCRIPTION` |
| `isCancelled` | `STATUS:CANCELLED` |
| `organizer`, `attendees` (rooms left out) | `ORGANIZER`, `ATTENDEE` with `PARTSTAT` |
| `displayName`, `surname`…, `nickName`, `emailAddresses`, phones, addresses, `birthday`, `companyName`, `jobTitle`, `personalNotes` | `FN`, `N`, `NICKNAME`, `EMAIL`, `TEL`, `ADR`, `BDAY`, `ORG`, `TITLE`, `NOTE` |

## Failures

As for [Google](google.md#failures): `unavailable` (with the backoff), `rate_limited` (with `Retry-After`), `auth` when Microsoft refuses the token (connect the account again), `internal` for an answer that cannot be read.

## Ipse's app at Microsoft (for maintainers)

Signing in needs Ipse's app at Microsoft. Its identifier is public; a build reads it from `IPSE_MICROSOFT_CLIENT_ID` when Ipse runs, else when it was built (the release workflow passes the repository variable of the same name). A build without it shows no Microsoft card.

1. In the [Microsoft Entra admin center](https://entra.microsoft.com/) (a free Azure account is enough), **App registrations → New registration**: the name Ipse, the account types **Accounts in any organizational directory and personal Microsoft accounts**.
2. **Authentication → Add a platform → Mobile and desktop applications**, redirect `http://127.0.0.1` (Microsoft ignores the port for it; if the page refuses the address, add it in the **Manifest**, `replyUrlsWithType`). **Allow public client flows**: yes. No client secret.
3. **API permissions**: Microsoft Graph, delegated, `Calendars.Read`, `Contacts.Read`, `offline_access`, `openid`, `email`. None needs an administrator for a personal account.
4. The **Application (client) ID** goes to the repository variable `IPSE_MICROSOFT_CLIENT_ID`.
5. **Branding & properties**: the publisher domain, then [publisher verification](https://learn.microsoft.com/entra/identity-platform/publisher-verification-overview) with a Microsoft AI Cloud Partner Program account. Without it, people at work or school see the app as unverified, and many organizations block it. It can take a few weeks: start it early.
