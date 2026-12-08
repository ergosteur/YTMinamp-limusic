// What the playlist editor's bottom buttons do (REM, MISC, and LIST to load a playlist or save
// the queue as one) on Limusic's real queue. Only the upcoming tracks can move or go: the playing row and the ones
// before it stay put, the same rule Limusic's own queue panel follows.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import * as api from '$lib/api';
import { auth, enqueue, playFrom, playback, toast } from '$lib/player.svelte';
import { importError, isSpotifyLink } from '$lib/import.svelte';
import { parseYtLink } from '$lib/ytlink';
import { flashMarquee } from './skinApi.js';
import { uiState } from './uiState.js';
import { markedRows, selectNone } from './selection.js';
import { isStation, openStationUrl, playPlaylistFile } from './radio.js';

/** Remove the selected tracks that are still to come, last first so the indices stay valid. */
export async function removeSelected() {
	const rows = markedRows(uiState.pl);
	if (!rows.length) return flashMarquee('Select a track first');
	const upcoming = rows.filter((i) => i > playback.queue.currentIndex);
	if (!upcoming.length) return flashMarquee("Can't remove a played track");
	for (const i of upcoming.reverse()) await api.removeFromQueue(i);
	selectNone(uiState.pl);
	if (upcoming.length < rows.length) flashMarquee('Played tracks stay put');
	else if (upcoming.length > 1) flashMarquee(`Removed ${upcoming.length} tracks`);
}

/** Crop to selected: remove every upcoming track that isn't selected, last first. */
export async function cropToSelected() {
	const keep = uiState.pl.marked;
	if (!keep.size) return flashMarquee('Select a track first');
	const { items, currentIndex } = playback.queue;
	let removed = 0;
	for (let i = items.length - 1; i > currentIndex; i--) {
		if (keep.has(i)) continue;
		await api.removeFromQueue(i);
		removed++;
	}
	selectNone(uiState.pl);
	flashMarquee(removed ? `Removed ${removed} tracks` : 'Nothing to crop');
}

/** Remove every upcoming track, last first so the indices stay valid. */
export async function clearUpcoming() {
	const { items, currentIndex } = playback.queue;
	for (let i = items.length - 1; i > currentIndex; i--) await api.removeFromQueue(i);
	selectNone(uiState.pl);
	flashMarquee('Queue cleared');
}

/**
 * Put the upcoming tracks in a new order, one move at a time (the backend has no bulk reorder).
 * @param {(upcoming: import('$lib/api').SongItem[]) => import('$lib/api').SongItem[]} order
 */
async function reorderUpcoming(order) {
	const { items, currentIndex } = playback.queue;
	const start = currentIndex + 1;
	const working = items.slice(start);
	const wanted = order([...working]);
	for (let t = 0; t < wanted.length; t++) {
		const from = working.indexOf(wanted[t], t);
		if (from === t) continue;
		await api.moveInQueue(start + from, start + t);
		working.splice(t, 0, ...working.splice(from, 1));
	}
}

/** @param {'title' | 'artist'} key */
export function sortUpcoming(key) {
	const text = (/** @type {import('$lib/api').SongItem} */ s) => (key === 'title' ? s.title : s.artists ?? '');
	return reorderUpcoming((up) => up.sort((a, b) => text(a).localeCompare(text(b)))).then(() =>
		flashMarquee(`Sorted by ${key}`)
	);
}

export function reverseUpcoming() {
	return reorderUpcoming((up) => up.reverse()).then(() => flashMarquee('Reversed'));
}

/** The library's playlists as last fetched, or null before the first fetch has come back. */
let known = /** @type {import('$lib/api').BrowseItem[] | null} */ (null);
let fetching = /** @type {Promise<import('$lib/api').BrowseItem[]> | null} */ (null);

/**
 * Fetch the library's playlists again (one fetch at a time). The account's come from YouTube
 * Music, seconds away at worst, so menus never wait on this: they show `libraryPlaylists()`.
 */
export function refreshLibrary() {
	fetching ??= api
		.getLibrary()
		.then((items) => {
			const playlists = items.filter((item) => item.kind === 'playlist');
			known = playlists;
			return playlists;
		})
		.finally(() => (fetching = null));
	return fetching;
}

/** Can't take songs whatever the page says: On Repeat is built here, Liked Music by liking. */
const NEVER = (/** @type {import('$lib/api').BrowseItem} */ p) => p.id === api.ON_REPEAT_ID || p.id === api.LIKED_MUSIC_ID;

/**
 * The playlists in `playlists` that accept songs: all but On Repeat, Liked Music and the ones the
 * playlist membership crawl found saved from someone else (`readonlyPlaylists`, as Limusic's own
 * picker does). A playlist the crawl hasn't seen yet still shows.
 * @param {import('$lib/api').BrowseItem[]} playlists
 */
export async function addablePlaylists(playlists) {
	const readOnly = await api.readonlyPlaylists().catch(() => /** @type {string[]} */ ([]));
	return playlists.filter((p) => !NEVER(p) && !readOnly.includes(p.id));
}

/**
 * Load the account into Limusic's `auth` if this window hasn't: the Winamp windows start the way
 * the mini player does (initApp's mini path), which never asks, so its checks (signed in, and
 * `ownedByUser`'s owner name) would see nobody. Sign-ins and sign-outs after it reach every window.
 */
export async function knowAccount() {
	if (!auth.account) auth.account = await api.getAccount().catch(() => null);
}

/**
 * A playlist just made here, at the top of the menus' list before the next fetch has it.
 * @param {import('$lib/api').BrowseItem} item
 */
export function notePlaylist(item) {
	if (known) known = [item, ...known.filter((p) => p.id !== item.id)];
}

/**
 * The library's playlists for a menu, straight away: the last fetch's, refreshed behind it for
 * next time. Before any fetch has come back, the ones on this machine (SQLite, instant) and
 * `loading: true` while the account's are still on their way.
 */
export async function libraryPlaylists() {
	let failed = false;
	const refresh = refreshLibrary().catch((e) => {
		console.error('library failed', e);
		failed = true;
		return null;
	});
	if (known) return { playlists: known, loading: false };
	const local = await api.getLocalPlaylists().catch(() => []);
	// A fetch that's nearly done (the window's own, from when it opened) is worth a moment.
	const quick = await Promise.race([refresh, new Promise((r) => setTimeout(() => r(null), 150))]);
	if (quick) return { playlists: /** @type {import('$lib/api').BrowseItem[]} */ (quick), loading: false };
	// The account's didn't come (in time, or at all): this machine's, still loading only if not failed.
	return { playlists: local, loading: !failed };
}

/** Play a playlist from the library, replacing the queue, as Limusic's own page does. */
export async function loadPlaylist(/** @type {import('$lib/api').BrowseItem} */ item) {
	const page = await api.getPlaylist(item.id);
	await playFrom(item, page.items, null, item.id, undefined, page.continuation);
}

/**
 * Save the queue as a new playlist: in the YouTube Music library, or only on this machine.
 * Named for when it was saved; rename it in Limusic.
 * @param {boolean} local
 */
export async function saveQueue(local) {
	const items = playback.queue.items;
	if (!items.length) return flashMarquee('The queue is empty');
	// A station or a file on disk has no YouTube identity: refuse rather than save part of it.
	if (!local && items.some((s) => api.isLocalId(s.video_id))) {
		const what = items.some((s) => isStation(s.video_id)) ? 'Radio stations' : 'Local files';
		return flashMarquee(`${what} can't go in a YouTube Music playlist: save it as a local playlist`, 8_000);
	}
	const stamp = new Date().toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	flashMarquee('Saving playlist...');
	const id = await api.createPlaylist(`Winamp queue ${stamp}`, local);
	if (local) await api.addToLocalPlaylist(id, items);
	else for (const item of items) await api.addToPlaylist(id, item.video_id, true);
	flashMarquee(`Saved ${items.length} tracks`);
	refreshLibrary().catch(() => {});
}

/**
 * Play a pasted YouTube / YouTube Music or Spotify link (the ADD menu's Open URL). Limusic's own
 * dialog goes to the item's page; Winamp mode has no pages, so it plays: a song now (radio after
 * it, as a click in Limusic does), a playlist or album in place of the queue, an artist's radio.
 * A Spotify track, album or artist is found on YouTube Music first, as Limusic's Open link does
 * (`openSpotifyLink`). A Spotify playlist is only answered: matching it track by track is the
 * import, a flow of its own (Import from Spotify). Any other web URL is internet radio: a stream,
 * or a playlist of them (radio.js).
 * @param {string} url
 * @returns {Promise<'played' | 'not-a-link' | 'spotify-playlist'>}
 */
export async function openLink(url) {
	if (isSpotifyLink(url)) return playSpotify(url.trim());
	const target = parseYtLink(url);
	if (!target) return !/youtu\.?be/i.test(url) && (await openStationUrl(url)) ? 'played' : 'not-a-link';
	await playTarget(target);
	return 'played';
}

/** Why a link wasn't played: `openLink`'s other answers. */
export const LINK_PROBLEMS = {
	'not-a-link': "That isn't a YouTube Music, Spotify or radio stream link",
	'spotify-playlist': 'A Spotify playlist: use Import from Spotify to bring it over'
};

/**
 * Links from outside the app while Winamp mode is open (`ytminamp <link>` against the running app,
 * MPRIS OpenUri; winamp.rs `take_links`): the first one among the arguments is played, as Open URL
 * would. The title ticker says why one couldn't be.
 * @returns {Promise<import('@tauri-apps/api/event').UnlistenFn>}
 */
export function followOpenLinks() {
	return listen('winamp-open-link', async (/** @type {{ payload: string[] }} */ e) => {
		const url = e.payload.find(
			(a) => !a.startsWith('-') && (isSpotifyLink(a) || parseYtLink(a) || /^https?:\/\//i.test(a))
		);
		try {
			const result = url ? await openLink(url) : 'not-a-link';
			if (result !== 'played') flashMarquee(LINK_PROBLEMS[result], 10_000);
		} catch (err) {
			console.error('open link failed', err);
			flashMarquee(`Couldn't open it: ${err}`, 10_000);
		}
	});
}

/**
 * Add what a link names to the queue (`ytminamp --add`, `--play-next`): a song, an album, a
 * playlist, a Spotify track or album found on YouTube Music, a radio stream, or a playlist file's
 * stations. Limusic's own message says how it went.
 * @param {string} link
 * @param {boolean} next after the current track, instead of at the end
 */
async function queueLink(link, next) {
	/** @type {{ kind: string, id: string } | null} */
	let target;
	if (isSpotifyLink(link)) {
		const found = await api.importResolve(link.trim()).catch((e) => {
			throw importError(e);
		});
		if (found.kind === 'playlist') throw LINK_PROBLEMS['spotify-playlist'];
		if (found.kind === 'song') return enqueue([found.song], next);
		target = found;
	} else target = parseYtLink(link);
	if (target?.kind === 'song') return enqueue([await api.song(target.id)], next);
	if (target?.kind === 'artist') throw "An artist can't be queued: open the link to play their radio";
	if (target) {
		const page = target.kind === 'album' ? await api.getAlbum(target.id) : await api.getPlaylist(target.id);
		const continuation = 'continuation' in page ? page.continuation : undefined;
		return enqueue(page.items, next, page.title ?? '', continuation);
	}
	// A web address is a radio stream or playlist; anything else, a playlist file.
	/** @type {api.SongItem[] | null} */
	let stations = null;
	if (/^https?:\/\//i.test(link)) {
		if (!/youtu\.?be/i.test(link)) stations = await invoke('radio_open_url', { url: link });
	} else if (/\.(m3u8?|pls)$/i.test(link)) stations = await invoke('radio_open_file', { path: link });
	if (!stations) throw LINK_PROBLEMS['not-a-link'];
	return enqueue(stations, next);
}

/**
 * Play what a link names now (`ytminamp --play <link>`): as Open URL would, or a playlist file's
 * stations.
 * @param {string} link
 */
async function playLink(link) {
	if (!isSpotifyLink(link) && !parseYtLink(link) && !/^https?:\/\//i.test(link)) {
		if (!/\.(m3u8?|pls)$/i.test(link)) throw LINK_PROBLEMS['not-a-link'];
		return playPlaylistFile(link);
	}
	const result = await openLink(link);
	if (result !== 'played') throw LINK_PROBLEMS[result];
}

/**
 * Play or queue the links the command line sends (cli.rs): those waiting now, and each one sent
 * from here on, in order. Both the Winamp window and Limusic's follow; Rust hands them to one.
 * @returns {() => void} stops listening
 */
export function followQueuedLinks() {
	let queue = Promise.resolve();
	const next = () => {
		queue = queue
			.then(async () => {
				/** @type {{ link: string, next: boolean, play: boolean }[]} */
				const waiting = await invoke('ytminamp_queued_links');
				for (const { link, next, play } of waiting) {
					await (play ? playLink(link) : queueLink(link, next)).catch((e) =>
						toast.error(`Couldn't ${play ? 'play' : 'queue'} it: ${e}`)
					);
				}
			})
			.catch((e) => console.error('opening command line links failed', e));
	};
	const unlisten = listen('ytminamp-queue', next);
	unlisten.then(next);
	return () => void unlisten.then((f) => f());
}

/** @param {string} link a Spotify link */
async function playSpotify(link) {
	/** @type {import('$lib/api').ImportResolved} */
	let found;
	try {
		found = await api.importResolve(link);
	} catch (e) {
		throw importError(e);
	}
	if (found.kind === 'playlist') return 'spotify-playlist';
	if (found.kind === 'song') await api.play(found.song);
	else await playTarget(found);
	return 'played';
}

/** @param {import('$lib/ytlink').LinkTarget} target */
async function playTarget(target) {
	if (target.kind === 'song') {
		await api.play(await api.song(target.id));
	} else if (target.kind === 'artist') {
		await api.startRadio('artist', target.id);
	} else {
		const page = target.kind === 'album' ? await api.getAlbum(target.id) : await api.getPlaylist(target.id);
		const source = { kind: target.kind, id: target.id, title: page.title ?? '' };
		const sourceId = 'playlistId' in page ? page.playlistId : target.id;
		const continuation = 'continuation' in page ? page.continuation : undefined;
		await playFrom(source, page.items, null, sourceId, undefined, continuation);
	}
}
