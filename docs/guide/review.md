# Your AI proposes, you decide

After an import, your memory holds what your apps knew, as they knew it: notes nobody has read, people saved as "Jo plombier", days with events but no account of them. Your AI can do that work, and add what you tell it. Nothing it suggests is written to your memory until you say yes: each proposal waits for you in one place, and can be accepted, refused or, once accepted, undone.

## 1. Let it propose

By default, an AI may read but not propose. In **Connected AIs**, turn on **Propose** for the categories it may work on: usually People, Agenda and Summaries. Or, from the command line:

```sh
ipse client set claude --propose people,agenda,summaries --vault ~/Ipse
```

It still sees only the categories it may read, and it gets no task about the others.

## 2. Ask it

Tell your AI *"remember that Aaron is training for a marathon"*, or ask it "Tidy up my memory" or "Summarize my last days". Ipse leaves it a list of tasks, and it goes through them:

- **Notes to read.** A contact's notes or an event's description become facts and relations: "Nurse in Nantes", "sister of Marc".
- **Who is this?** For someone saved under a first name, a nickname or "Mum", it asks you, in one short question, using what Ipse knows (phone, email, the last events with them).
- **Summaries.** The days that ended, then the weeks, months and years once their days are written, in your memory's language.
- **The same person twice.** Ipse finds people sharing an email or a phone on its own, after each import (`ipse duplicates --vault ~/Ipse` looks again). Your AI can propose others it recognizes, saying why.

Questions come a few at a time, at most three a day, and nobody is asked about twice. You can ask again whenever you like: there is only work when something new arrived. `ipse tasks list --vault ~/Ipse` shows the tasks as your AI sees them.

## 3. Review what it proposes

**To review**, in the side bar and on the home screen, shows how many proposals wait. From the command line: `ipse proposals list`, then `show`, `accept`, `refuse` or `undo` followed by the proposal's first characters.

Each proposal says:

- **Who** proposed it: the AI by the name you gave it, Ipse itself (possible duplicates), or one of your sources that changed a file you had edited.
- **Why**, in the AI's words: "Marc told me during our conversation."
- **What it changes**, file by file: what would be added in green with a +, what would go in red with a −.

Then:

- **Accept**: the files change, as one change in **History**.
- **Several at once**: tick them in the list, then accept them together. Each is still its own change, and can be undone on its own.
- **Refuse**, with a reason if you like: "She is a midwife, not a nurse." Nothing changes; your AI reads your answer and the task comes back to it, so it can do better.
- **Undo**, on a proposal you accepted (under **Decided recently**, or in **History**): the files are back as they were before it. Undoing is a change too; history keeps both.
- **No longer applies**: the files changed since the AI proposed it. It can only be refused; ask your AI again.

Two kinds read differently:

- **The same person twice.** The proposal shows both files and what each brings. **Merge** keeps one file with everything from both, and the links to the other now point to it. **These are two people** keeps them apart for good: Ipse will not propose them again.
- **Who is this?** People saved under a first name or a nickname, with what Ipse knows about them. Type their full name and, if you like, who they are to you ("plumber", "sister"); the old name stays as another name, so searching for it still finds them. **I don't know** and you are not asked again.

## Changing your mind later

Every change, yours, your AI's or your sources', is listed in **History**, with who made it, and can be undone from there. The files are plain Markdown: you can always read them, or edit them in any editor.

## Good to know

- An AI that runs online sends what it reads to its maker. For sensitive categories, prefer an AI that runs on your computer, such as one in LM Studio (`ipse client add "LM Studio" --local`).
- An AI you trust can be allowed to accept some changes without waiting, each still undone in one click: summaries, kinds of events, new files. See **Connected AIs**.
