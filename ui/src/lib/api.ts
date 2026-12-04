// The core's JSON API, on the same local server. Types come from the Rust types
// (generated in ./types by `cargo test`), so the two never drift.
import type { AppInfo } from './types/AppInfo.ts';
import type { ExportView } from './types/ExportView.ts';
import type { EventsView } from './types/EventsView.ts';
import type { FileView } from './types/FileView.ts';
import type { HomeView } from './types/HomeView.ts';
import type { PeopleView } from './types/PeopleView.ts';
import type { DecisionView } from './types/DecisionView.ts';
import type { InboxView } from './types/InboxView.ts';
import type { ProposalView } from './types/ProposalView.ts';

export type { AppInfo, DecisionView, EventsView, FileView, HomeView, InboxView, PeopleView, ProposalView };
export type { ProposalLine } from './types/ProposalLine.ts';
export type { DayNoteView } from './types/DayNoteView.ts';
export type { ExportView } from './types/ExportView.ts';
import type { DayNoteView } from './types/DayNoteView.ts';
export type { AisView } from './types/AisView.ts';
export type { OfferView } from './types/OfferView.ts';
export type { AiView } from './types/AiView.ts';
export type { CategoryView } from './types/CategoryView.ts';
export type { ConnectedView } from './types/ConnectedView.ts';
export type { AppView } from './types/AppView.ts';
import type { AisView } from './types/AisView.ts';
import type { PhraseView } from './types/PhraseView.ts';
export type { PhraseView };
export type { KeyState } from './types/KeyState.ts';
import type { MapView } from './types/MapView.ts';
export type { MapView };
export type { MapPlaceView } from './types/MapPlaceView.ts';
import type { TimelineView } from './types/TimelineView.ts';
export type { TimelineView };
export type { YearView } from './types/YearView.ts';
export type { MonthView } from './types/MonthView.ts';
import type { ConnectedView } from './types/ConnectedView.ts';
import type { EventKindView } from './types/EventKindView.ts';
import type { SourcesChange } from './types/SourcesChange.ts';
import type { SourcesView } from './types/SourcesView.ts';
import type { CommunityOffer } from './types/CommunityOffer.ts';
import type { CommunityView } from './types/CommunityView.ts';
export type { EventKindView, SourcesChange, SourcesView, CommunityOffer, CommunityView };
export type { SourceView } from './types/SourceView.ts';
import type { HistoryView } from './types/HistoryView.ts';
import type { AccessesView } from './types/AccessesView.ts';
import type { RunsView } from './types/RunsView.ts';
import type { DiagnosticsView } from './types/DiagnosticsView.ts';
import type { UndoneView } from './types/UndoneView.ts';
import type { SummariesView } from './types/SummariesView.ts';
import type { SummaryView } from './types/SummaryView.ts';
export type { SummariesView, SummaryView };
import type { QuestionsView } from './types/QuestionsView.ts';
import type { SettingsView } from './types/SettingsView.ts';
export type { SettingsView };
import type { DiskView } from './types/DiskView.ts';
export type { DiskView };
import type { GuideView } from './types/GuideView.ts';
import type { NotesView } from './types/NotesView.ts';
import type { AboutView } from './types/AboutView.ts';
export type { AboutView, GuideView, NotesView };
/** What the person says about themselves in the welcome guide (issue #356). */
export type About = { birthday?: string; city?: string; work?: string; projects?: string[]; interests?: string };
export type { StepView } from './types/StepView.ts';
import type { MemoryView } from './types/MemoryView.ts';
import type { ListView } from './types/ListView.ts';
import type { SearchView } from './types/SearchView.ts';
export type { MemoryView, ListView, SearchView };
export type { StateView } from './types/StateView.ts';
export type { FoundView } from './types/FoundView.ts';
export type { FoundGroupView } from './types/FoundGroupView.ts';
export type { QuestionsView };
export type { QuestionView } from './types/QuestionView.ts';
export type { HistoryView, AccessesView, RunsView, DiagnosticsView };
export type { ChangeLine } from './types/ChangeLine.ts';
export type { RunView } from './types/RunView.ts';
export type { FileChangesView } from './types/FileChangesView.ts';
export type { ChangeView } from './types/ChangeView.ts';
export type { EventView } from './types/EventView.ts';
export type { EntityView } from './types/EntityView.ts';
export type { LinkView } from './types/LinkView.ts';
import type { EditView } from './types/EditView.ts';
import type { TextView } from './types/TextView.ts';
import type { SavedView } from './types/SavedView.ts';
export type { EditView, SavedView };
import type { AroundView } from './types/AroundView.ts';
export type { AroundView };
export type { AroundEventView } from './types/AroundEventView.ts';
export type { SharedView } from './types/SharedView.ts';
export type { LinkedView } from './types/LinkedView.ts';
export type { AroundReminderView } from './types/AroundReminderView.ts';
export type { SectionView } from './types/SectionView.ts';
export type { NodeView } from './types/NodeView.ts';
export type { LinkField } from './types/LinkField.ts';
export type { RelationField } from './types/RelationField.ts';

/** What the form sends to save a file: the keys it shows, facts by their place in the
 * form as read, relations and notes. */
export type Draft = {
	keys: Record<string, string | string[] | null>;
	facts?: { was: number | null; text: string }[];
	relations?: { word: string; target: string; display?: string | null }[];
	notes?: string;
	/** The category it moves to (issue #359); left out, it stays where it is. */
	category?: string;
};

/** The session ended (the server was restarted, or the cookie is gone). */
export class SessionEnded extends Error {}

/** The answer for a file that does not exist. */
export class NotFound extends Error {}

/** A decision that no longer fits the memory: already decided, changed since, or a value
 * Ipse cannot keep. Its message says why, in English, when the server gave one. */
export class Conflict extends Error {}

async function get<T>(path: string, params: Record<string, string | number | undefined> = {}): Promise<T> {
	const query = new URLSearchParams();
	for (const [key, value] of Object.entries(params)) if (value !== undefined && value !== '') query.set(key, String(value));
	const url = query.size ? `${path}?${query}` : path;
	const response = await fetch(url, { headers: { accept: 'application/json' } });
	if (response.status === 401 || response.status === 403) throw new SessionEnded();
	if (response.status === 404) throw new NotFound();
	if (!response.ok) throw new Error(`${path}: ${response.status}`);
	return (await response.json()) as T;
}

/** Sends a decision as JSON; the server checks it comes from this page. */
async function post<T>(path: string, body: unknown = {}): Promise<T> {
	const response = await fetch(path, {
		method: 'POST',
		headers: { accept: 'application/json', 'content-type': 'application/json' },
		body: JSON.stringify(body)
	});
	if (response.status === 401 || response.status === 403) throw new SessionEnded();
	if (response.status === 404) throw new NotFound();
	if (response.status === 409) {
		const answer = (await response.json().catch(() => ({}))) as { error?: string };
		throw new Conflict(answer.error ?? '');
	}
	if (!response.ok) throw new Error(`${path}: ${response.status}`);
	return (await response.json()) as T;
}

/** Sends a file to import, as it is; the server writes it to disk as it arrives. */
async function upload(file: File, connector?: string): Promise<SourcesChange> {
	const query = new URLSearchParams({ name: file.name, ...(connector ? { connector } : {}) });
	const response = await fetch(`/api/sources/import?${query}`, {
		method: 'POST',
		headers: { accept: 'application/json', 'content-type': 'application/octet-stream' },
		body: file
	});
	if (response.status === 401 || response.status === 403) throw new SessionEnded();
	if (!response.ok) throw new Error(`import: ${response.status}`);
	return (await response.json()) as SourcesChange;
}

const proposal = (id: string) => `/api/proposals/${encodeURIComponent(id)}`;

export const api = {
	app: () => get<AppInfo>('/api/app'),
	/** Writes the memory's .zip (issue #267); it is then downloaded once from `href`. */
	exportZip: () => post<ExportView>('/api/export'),
	home: () => get<HomeView>('/api/home'),
	/** The notes of one day (issue #277); missing when it has none. */
	dayNote: (day: string) => get<DayNoteView>(`/api/notes/${encodeURIComponent(day)}`),
	/** Adds a line to today's notes, as the person's: the tray and the phone use it too. */
	addNote: (text: string) => post<DayNoteView>('/api/notes', { text }),
	people: (q?: string, offset?: number) => get<PeopleView>('/api/people', { q, offset }),
	events: (from?: string, to?: string) => get<EventsView>('/api/events', { from, to }),
	file: (id: string) => get<FileView>(`/api/file/${encodeURIComponent(id)}`),
	proposals: () => get<InboxView>('/api/proposals'),
	proposal: (id: string) => get<ProposalView>(proposal(id)),
	accept: (id: string) => post<DecisionView>(`${proposal(id)}/accept`),
	acceptAll: (ids: string[]) => post<DecisionView>('/api/proposals/accept', { ids }),
	refuse: (id: string, comment?: string) => post<DecisionView>(`${proposal(id)}/refuse`, { comment: comment || undefined }),
	undo: (id: string) => post<DecisionView>(`${proposal(id)}/undo`),
	ais: () => get<AisView>('/api/ais'),
	connect: (name: string, local: boolean, openAll: boolean, install?: string, app?: string) =>
		post<ConnectedView>('/api/ais', { name, local, open_all: openAll, install, app }),
	setRights: (id: string, read: string[], propose: string[]) =>
		post<AisView>(`/api/ais/${encodeURIComponent(id)}/rights`, { read, propose }),
	disconnect: (id: string) => post<AisView>(`/api/ais/${encodeURIComponent(id)}/remove`),
	/** Accepts, or stops accepting, one kind of change from this AI in advance. */
	autoAccept: (id: string, standing: string, on: boolean) => post<AisView>(`/api/ais/${encodeURIComponent(id)}/auto`, { standing, on }),
	/** Lets an AI note on its own what is worth remembering, or stops it (issue #246). */
	noteOnItsOwn: (id: string, on: boolean) => post<AisView>(`/api/ais/${encodeURIComponent(id)}/note`, { on }),
	/** Says no to an offer to accept one kind of change in advance. */
	declineOffer: (id: string, standing: string) => post<AisView>(`/api/ais/${encodeURIComponent(id)}/decline`, { standing }),
	addCategory: (label: string, sensitive: boolean, openTo: string[]) =>
		post<AisView>('/api/categories', { label, sensitive, open_to: openTo }),
	/** A new key's recovery phrase, shown once, and the three words to give back (decision 0021). */
	recoveryPhrase: () => post<PhraseView>('/api/encryption/phrase'),
	/** Encrypts a sensitive category; `words` are those asked back, for a new key. */
	encryptCategory: (category: string, words: [number, string][] = []) =>
		post<AisView>('/api/encryption/encrypt', { category, words }),
	decryptCategory: (category: string) => post<AisView>('/api/encryption/decrypt', { category }),
	/** Gives the recovery phrase on this computer: the encrypted files open here. */
	unlock: (phrase: string) => post<AisView>('/api/encryption/unlock', { phrase }),
	/** Rewrites the history without the category's versions in clear; cannot be undone. */
	forgetHistory: (category: string) => post<AisView>('/api/encryption/forget', { category }),
	history: (offset?: number) => get<HistoryView>('/api/history', { offset }),
	undoChange: (id: string) => post<UndoneView>(`/api/history/${encodeURIComponent(id)}/undo`),
	accesses: () => get<AccessesView>('/api/accesses'),
	runs: () => get<RunsView>('/api/runs'),
	map: () => get<MapView>('/api/map'),
	/** The years, of the events that link to the file `person` when given. */
	timeline: (person?: string, work = false) => get<TimelineView>('/api/timeline', { person, work: work ? '1' : undefined }),
	kind: (kind: string) => get<EventKindView>(`/api/kinds/${encodeURIComponent(kind)}`),
	sources: () => get<SourcesView>('/api/sources'),
	importFile: upload,
	followCalendar: (link: string, name: string) => post<SourcesChange>('/api/sources/follow', { link, name }),
	connectAccount: (url: string, user: string, password: string, name: string) =>
		post<SourcesChange>('/api/sources/connect', { url, user, password, name }),
	connectServer: (connector: string, url: string, token: string, name: string) =>
		post<SourcesChange>('/api/sources/connect-server', { connector, url, token, name }),
	signIn: (provider: string) => post<SourcesChange>('/api/sources/sign-in', { provider }),
	signInStatus: (provider: string) => post<SourcesChange>('/api/sources/sign-in-status', { provider }),
	chooseOne: (instance: string, choice: string) => post<SourcesChange>('/api/sources/choose-one', { instance, choice }),
	setPositions: (instance: string, on: boolean) => post<SourcesChange>('/api/sources/positions', { instance, on }),
	chooseCollections: (instance: string, collections: string[]) =>
		post<SourcesChange>('/api/sources/choose', { instance, collections }),
	syncSource: (instance: string) => post<SourcesChange>('/api/sources/sync', { instance }),
	unfollow: (instance: string) => post<SourcesChange>('/api/sources/unfollow', { instance }),
	inspectConnector: (folder: string) => post<CommunityOffer>('/api/sources/community/inspect', { folder }),
	installConnector: (folder: string, fingerprint: string, secrets: Record<string, string>) =>
		post<SourcesChange>('/api/sources/community/install', { folder, fingerprint, secrets }),
	removeConnector: (id: string) => post<SourcesChange>('/api/sources/community/remove', { id }),
	diagnostics: (instance: string) => get<DiagnosticsView>(`/api/runs/${encodeURIComponent(instance)}/diagnostics`),
	summaries: (period: string, offset?: number, before?: string) => get<SummariesView>('/api/summaries', { period, offset, before }),
	correctSummary: (period: string, start: string, text: string) =>
		post<SummaryView>(`/api/summaries/${encodeURIComponent(period)}/${encodeURIComponent(start)}`, { text }),
	questions: () => get<QuestionsView>('/api/questions'),
	answer: (id: string, name: string, word: string) =>
		post<QuestionsView>(`/api/questions/${encodeURIComponent(id)}/answer`, { name, word: word.trim() || undefined }),
	skipQuestion: (id: string) => post<QuestionsView>(`/api/questions/${encodeURIComponent(id)}/skip`),
	settings: () => get<SettingsView>('/api/settings'),
	/** Whether the disk holding the memory is encrypted (issue #262). */
	disk: () => get<DiskView>('/api/disk'),
	memory: () => get<MemoryView>('/api/memory'),
	list: (folder: string, q?: string, offset?: number) => get<ListView>(`/api/memory/${encodeURIComponent(folder)}`, { q, offset }),
	/** The memory's files matching `q`, by kind; with `few`, a few of each kind. */
	search: (q: string, few = false) => get<SearchView>('/api/search', { q, few: few ? 1 : undefined }),
	/** Everything around a file; with `section`, that section's items from `offset`. */
	around: (id: string, section?: string, offset?: number) => get<AroundView>('/api/around', { id, section, offset }),
	editForm: (id: string) => get<EditView>(`/api/file/${encodeURIComponent(id)}/edit`),
	fileText: (id: string) => get<TextView>(`/api/file/${encodeURIComponent(id)}/text`),
	saveText: (id: string, version: string, text: string) => post<FileView>(`/api/file/${encodeURIComponent(id)}/text`, { version, text }),
	saveFile: (id: string, version: string, draft: Draft) =>
		post<FileView>(`/api/file/${encodeURIComponent(id)}/edit`, { version, ...draft }),
	/** A quick note on a file (issue #277): saved at once as the person's, dated today. */
	note: (id: string, text: string) => post<FileView>(`/api/file/${encodeURIComponent(id)}/note`, { text }),
	deleteFile: (id: string, version: string) => post<SavedView>(`/api/file/${encodeURIComponent(id)}/delete`, { version }),
	createFile: (kind: string, draft: Draft, stem?: string) =>
		post<SavedView>('/api/files', {
			kind,
			keys: draft.keys,
			facts: draft.facts?.map((f) => f.text) ?? [],
			relations: draft.relations ?? [],
			notes: draft.notes || undefined,
			stem
		}),
	ownId: (file: string) => post<MemoryView>('/api/files/copies', { file }),
	changeSettings: (language: string, time_zone: string) => post<SettingsView>('/api/settings', { language, time_zone }),
	hideFirstSteps: () => post<NotesView>('/api/guide', { hide: true }),
	sawScreen: (screen: string) => post<NotesView>('/api/guide', { seen: screen }),
	welcomed: () => post<NotesView>('/api/guide', { welcomed: true }),
	aboutMe: (about: About) => post<AboutView>('/api/guide/about', about)
};
