// Installing a skin file, from wherever it comes: the Skins menu's and the Skin Browser's Load
// skin…, and files the system asks YTMinamp to open (a double-click in the file manager,
// `ytminamp skin.wsz`; winamp.rs `take_skin_args`). Checked first (`skin::check`), then asked
// about, unless the Skin Browser's "Ask before installing skins" is off.
import { listen } from '@tauri-apps/api/event';
import { ask, message } from '@tauri-apps/plugin-dialog';
import * as api from '$lib/api';
import { logUi } from '$lib/errlog';
import { flashMarquee } from './skinApi.js';

/** winamp.json's key for that checkbox; on unless false. */
export const ASK_PREF = 'skinInstallAsk';

/**
 * Text from a file for a dialog. On Linux the dialog library (rfd's GTK backend) hands the message
 * to GTK as a printf format, so a `%` in a file name must never reach it: shown as a look-alike.
 * Control and text-direction characters, which could disguise a name, become spaces.
 */
const shown = (/** @type {unknown} */ text) =>
	String(text)
		.replace(/%/g, '\uff05')
		.replace(/[\u0000-\u001f\u007f-\u009f\u200e\u200f\u2028-\u202e\u2066-\u2069]/g, ' ');

/**
 * The question about a new skin.
 * @param {api.CheckedSkin} skin @param {string} path
 */
function question(skin, path) {
	const lines = [`Install the skin \u201c${shown(skin.name)}\u201d and switch to it?`];
	if (skin.replaces) lines.push('It replaces a different skin of the same name in the skins folder.');
	lines.push('Only install skins from sources you trust.');
	lines.push(`${shown(path)} (${Math.ceil(skin.size / 1024)} KB)`);
	lines.push(
		skin.undrawn.length
			? `Checked: no programs inside. Damaged or unsupported, and left out: ${shown(skin.undrawn.join(', '))}.`
			: 'Checked: a complete Winamp skin, with no programs inside.'
	);
	return lines.join('\n\n');
}

/**
 * Check the skin file at `path`, ask, and copy it into the skins folder. A file that fails the
 * check is reported. Replacing a different skin is asked about even with asking turned off.
 * @param {string} path
 * @param {{ opened?: boolean }} [from] `opened`: by the system, not picked here, so switching to
 * one that's already installed is asked about too.
 * @returns {Promise<string | null>} the skin's path in the folder, to switch to; null if refused
 * or declined
 */
export async function installSkin(path, { opened = false } = {}) {
	try {
		const skin = await api.checkWszSkin(path);
		/** @type {Record<string, unknown>} */
		const prefs = await api.winampPrefs().catch(() => ({}));
		const asking = prefs[ASK_PREF] !== false;
		const title = 'Winamp skin';
		if (skin.installed) {
			const yes =
				!opened ||
				!asking ||
				(await ask(`Switch to the skin \u201c${shown(skin.name)}\u201d?\n\n${shown(path)}`, { title }));
			return yes ? skin.installed : null;
		}
		if (asking || skin.replaces) {
			const options = { title, kind: /** @type {const} */ ('warning'), okLabel: 'Install', cancelLabel: 'Cancel' };
			if (!(await ask(question(skin, path), options))) return null;
		} else if (skin.undrawn.length) {
			flashMarquee(`Skin installed without ${skin.undrawn.join(', ')}`, 10_000);
		}
		return await api.importWszSkin(path, skin.replaces, skin.digest);
	} catch (e) {
		logUi('warn', `skin not installed: ${path}: ${e}`);
		await message(`The skin wasn't installed.\n\n${shown(path)}\n\n${shown(e)}`, { title: 'Winamp skin', kind: 'error' });
		return null;
	}
}

/**
 * Offer the skin that's waiting now (the app was launched with it) and each one opened from here
 * on, one at a time.
 * @param {(path: string) => unknown} switchSkin
 * @returns {() => void} stops listening
 */
export function followOpenedSkins(switchSkin) {
	let queue = Promise.resolve();
	const next = () => {
		queue = queue
			.then(async () => {
				const path = await api.openedWszSkin();
				const installed = path && (await installSkin(path, { opened: true }));
				if (installed) await switchSkin(installed);
			})
			.catch((e) => logUi('warn', `opening a skin failed: ${e}`));
	};
	const unlisten = listen('winamp-open-skin', next);
	unlisten.then(next);
	return () => void unlisten.then((f) => f());
}
