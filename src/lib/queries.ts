import {
	type QueryClient,
	useMutation,
	useQueries,
	useQuery,
	useQueryClient,
} from "@tanstack/react-query";
import { api, Channel, sendMessageRaw } from "./api";
import type { Chapter, ChatEvent, Message, SavedFilter } from "./bindings";
import {
	appendDelta,
	bindMessage,
	endStream,
	setStatus,
	setWebSuggestions,
} from "./streams";

export const keys = {
	settings: ["settings"] as const,
	models: ["models"] as const,
	projects: ["projects"] as const,
	chapters: (projectId: string) => ["chapters", projectId] as const,
	savedTags: ["saved-tags"] as const,
	conversations: ["conversations"] as const,
	conversationCost: (id: string) => ["conversation-cost", id] as const,
	search: (q: string) => ["conversations", "search", q] as const,
	messageSearch: (q: string) => ["conversations", "message-search", q] as const,
	messages: (conversationId: string) => ["messages", conversationId] as const,
	/** Prefix of every document list, whatever the scope. */
	documents: ["documents"] as const,
	documentsIn: (scope: string | null) => ["documents", scope] as const,
	passage: (id: string) => ["passage", id] as const,
	layout: (id: string) => ["layout", id] as const,
	source: (conversationId: string, handle: number) =>
		["source", conversationId, handle] as const,
	savedSource: (itemId: string, handle: number) =>
		["saved-source", itemId, handle] as const,
	/** Prefix of every saved-items list, whatever the filter. */
	saved: ["saved"] as const,
	savedIn: (filter: SavedFilter) => ["saved", filter] as const,
	librarySearch: (q: string, scope: string | null, meaning: boolean) =>
		["library-search", scope, meaning, q] as const,
};

export function useSettings() {
	return useQuery({ queryKey: keys.settings, queryFn: api.getSettings });
}

export function useModels(enabled: boolean) {
	return useQuery({
		queryKey: keys.models,
		queryFn: api.listAllModels,
		enabled,
		staleTime: 10 * 60_000,
	});
}

export function useProjects() {
	return useQuery({ queryKey: keys.projects, queryFn: api.listProjects });
}

export function useChapters(projectId: string) {
	return useQuery({
		queryKey: keys.chapters(projectId),
		queryFn: () => api.listChapters(projectId),
	});
}

const allChapters = (results: { data?: Chapter[] }[]) =>
	results.flatMap((r) => r.data ?? []);

/** The folders of every project, for naming the folder of a saved item. */
export function useAllChapters(): Chapter[] {
	const projects = useProjects();
	return useQueries({
		queries: (projects.data ?? []).map((p) => ({
			queryKey: keys.chapters(p.id),
			queryFn: () => api.listChapters(p.id),
		})),
		combine: allChapters,
	});
}

/** Every saved-item tag with the number of items that have it. */
export function useSavedTags() {
	return useQuery({ queryKey: keys.savedTags, queryFn: api.listSavedTags });
}

/** Every conversation, archived included. The sidebar groups them on the client. */
export function useConversations() {
	return useQuery({
		queryKey: keys.conversations,
		queryFn: () => api.listConversations({ includeArchived: true }),
	});
}

export function useConversationSearch(query: string) {
	const q = query.trim();
	return useQuery({
		queryKey: keys.search(q),
		queryFn: () => api.listConversations({ includeArchived: true, query: q }),
		enabled: q.length > 0,
	});
}

/** Messages that match, with a snippet each. Under the `conversations` key so new replies refresh it. */
export function useMessageSearch(query: string) {
	const q = query.trim();
	return useQuery({
		queryKey: keys.messageSearch(q),
		queryFn: () => api.searchMessages(q),
		enabled: q.length > 0,
	});
}

export function useMessages(conversationId: string | null) {
	return useQuery({
		queryKey: keys.messages(conversationId ?? ""),
		queryFn: () => api.listMessages(conversationId as string),
		enabled: conversationId !== null,
	});
}

/** Documents in a project, or the whole library when `scope` is null. */
export function useDocuments(scope: string | null) {
	return useQuery({
		queryKey: keys.documentsIn(scope),
		queryFn: () => api.listDocuments(scope),
	});
}

/**
 * Search over document text. Keyword search is free and fast, so it can follow every keystroke.
 * Meaning search can cost an API call: pass a query that has settled, and `enabled` only when
 * the search model is ready.
 */
export function useLibrarySearch(
	query: string,
	scope: string | null,
	meaning: boolean,
	enabled = true,
) {
	const q = query.trim();
	return useQuery({
		queryKey: keys.librarySearch(q, scope, meaning),
		queryFn: () => api.searchLibrary(q, scope, meaning),
		enabled: enabled && q.length > 0 && (!meaning || q.length >= 3),
	});
}

/** The saved copy of a cited passage. Only asked for when the document or passage is gone. */
export type SourceRef =
	| { conversationId: string; handle: number }
	| { savedItemId: string; handle: number };

export function useSource(source: SourceRef | null, enabled: boolean) {
	return useQuery({
		queryKey:
			source && "savedItemId" in source
				? keys.savedSource(source.savedItemId, source.handle)
				: keys.source(
						source && "conversationId" in source ? source.conversationId : "",
						source?.handle ?? 0,
					),
		queryFn: () => {
			if (!source) throw new Error("No source");
			return "savedItemId" in source
				? api.getSavedSource(source.savedItemId, source.handle)
				: api.getSource(source.conversationId, source.handle);
		},
		enabled: enabled && source !== null,
		staleTime: Number.POSITIVE_INFINITY,
	});
}

/** Saved items, newest first. */
export function useSaved(filter: SavedFilter) {
	return useQuery({
		queryKey: keys.savedIn(filter),
		queryFn: () => api.listSaved(filter),
	});
}

/** Layout regions of a document, for the developer view. */
export function useLayout(documentId: string, enabled: boolean) {
	return useQuery({
		queryKey: keys.layout(documentId),
		queryFn: () => api.getLayout(documentId),
		enabled,
		// layout arrives in the background, so look again now and then
		refetchInterval: (q) => (q.state.data?.length ? false : 5000),
	});
}

/** A stored passage with its line boxes. Passages never change, so it is cached for good. */
export function usePassage(passageId: string | null) {
	return useQuery({
		queryKey: keys.passage(passageId ?? ""),
		queryFn: () => api.getPassage(passageId as string),
		enabled: passageId !== null,
		staleTime: Number.POSITIVE_INFINITY,
	});
}

/** Mutation that refreshes the given query keys when it succeeds. */
export function useApiMutation<A, R>(
	fn: (arg: A) => Promise<R>,
	invalidate: readonly (readonly unknown[])[],
) {
	const qc = useQueryClient();
	return useMutation({
		mutationFn: fn,
		onSuccess: () => {
			for (const queryKey of invalidate) qc.invalidateQueries({ queryKey });
		},
	});
}

/**
 * Sends a message and wires up streaming. The reply's text goes to the live store, and the
 * final message replaces the placeholder in the query cache when the stream ends.
 */
export async function sendMessage(
	qc: QueryClient,
	conversationId: string,
	content: string,
) {
	let pending = "";
	let frame = 0;
	let finishedEarly: Message | null = null;
	let started = false;
	let suggestions: string | null = null;

	const settle = (message: Message) => {
		if (suggestions) setWebSuggestions(message.id, suggestions);
		endStream(conversationId);
		qc.setQueryData<Message[]>(keys.messages(conversationId), (old) =>
			old?.map((m) => (m.id === message.id ? message : m)),
		);
		qc.invalidateQueries({ queryKey: keys.conversations });
	};

	const channel = new Channel<ChatEvent>();
	channel.onmessage = (ev) => {
		if (ev.type === "delta") {
			pending += ev.text;
			if (!frame) {
				// Batch to one render per frame.
				frame = requestAnimationFrame(() => {
					frame = 0;
					appendDelta(conversationId, pending);
					pending = "";
				});
			}
			return;
		}
		if (ev.type === "tool") {
			setStatus(conversationId, ev.summary);
			return;
		}
		if (ev.type === "webSuggestions") {
			suggestions = ev.html;
			return;
		}
		cancelAnimationFrame(frame);
		frame = 0;
		pending = "";
		if (started) settle(ev.message);
		else finishedEarly = ev.message;
	};

	const result = await sendMessageRaw(conversationId, content, channel);
	started = true;
	const assistant = finishedEarly ?? result.assistantMessage;
	if (suggestions) setWebSuggestions(assistant.id, suggestions);
	qc.setQueryData<Message[]>(keys.messages(conversationId), (old) => [
		...(old ?? []),
		result.userMessage,
		assistant,
	]);
	qc.invalidateQueries({ queryKey: keys.conversations });
	if (finishedEarly) endStream(conversationId);
	else bindMessage(conversationId, result.assistantMessage.id);
}
