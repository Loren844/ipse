import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { startIpse, type Running } from './ipse.ts';

let ipse: Running;
test.beforeEach(async () => {
	ipse = await startIpse('Inès Roux', 'fr');
});
test.afterEach(() => ipse.stop());

/** Réglages, from the menu under the owner's name (#176). */
async function openSettings(page: Page) {
	await page.getByRole('button', { name: /^Mémoire de/ }).click();
	await page.getByRole('menuitem', { name: 'Réglages' }).click();
}

const ground = (page: Page) => page.evaluate(() => getComputedStyle(document.body).backgroundColor);

test('choose the theme: system, light or dark, kept in this browser', async ({ page }) => {
	await page.emulateMedia({ colorScheme: 'light' });
	await page.goto(ipse.url);
	await openSettings(page);
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Réglages');
	const themes = page.getByRole('group', { name: 'Thème' });
	await expect(themes.getByRole('button', { name: 'Comme le système' })).toHaveAttribute('aria-pressed', 'true');
	await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
	const light = await ground(page);

	// The system turns dark: the page follows.
	await page.emulateMedia({ colorScheme: 'dark' });
	await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
	expect(await ground(page)).not.toBe(light);

	// Light, whatever the system says; kept after a reload, and set before the page paints.
	await themes.getByRole('button', { name: 'Clair' }).click();
	await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
	await page.reload({ waitUntil: 'domcontentloaded' });
	expect(await page.locator('html').getAttribute('data-theme')).toBe('light');
	await expect(themes.getByRole('button', { name: 'Clair' })).toHaveAttribute('aria-pressed', 'true');
	await themes.getByRole('button', { name: 'Sombre' }).click();
	await page.emulateMedia({ colorScheme: 'light' });
	await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});

/** WCAG contrast ratio of two `rgb()` colours. */
function contrast(a: string, b: string): number {
	const lum = (c: string) => {
		const [r, g, bl] = c.match(/\d+(\.\d+)?/g)!.slice(0, 3).map(Number).map((v) => {
			const s = v / 255;
			return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
		});
		return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
	};
	const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
	return (x + 0.05) / (y + 0.05);
}

test('both themes are readable', async ({ page }) => {
	await page.goto(ipse.url);
	await openSettings(page);
	for (const name of ['Clair', 'Sombre']) {
		await page.getByRole('group', { name: 'Thème' }).getByRole('button', { name }).click();
		const colours = await page.evaluate(() => {
			const probe = document.createElement('span');
			document.body.append(probe);
			const read = (variable: string) => {
				probe.style.color = `var(${variable})`;
				return getComputedStyle(probe).color;
			};
			const out = Object.fromEntries(
				['--ground', '--surface', '--text', '--muted', '--thread', '--thread-ink', '--on-thread', '--added', '--warn'].map((v) => [v, read(v)])
			);
			probe.remove();
			return out;
		});
		const pairs: [string, string, number][] = [
			['--text', '--ground', 7],
			['--text', '--surface', 7],
			['--muted', '--ground', 4.5],
			['--muted', '--surface', 4.5],
			['--thread-ink', '--surface', 4.5],
			['--on-thread', '--thread', 4.5],
			['--added', '--surface', 4.5],
			['--warn', '--surface', 4.5],
			['--thread', '--surface', 3]
		];
		for (const [fg, bg, min] of pairs)
			expect(contrast(colours[fg], colours[bg]), `${name}: ${fg} on ${bg}`).toBeGreaterThanOrEqual(min);
	}
});

test('the memory’s language and time zone, saved as the person’s change', async ({ page }) => {
	await page.goto(ipse.url);
	await openSettings(page);
	await expect(page.getByTestId('version')).toHaveText(/^Ipse \d+\.\d+\.\d+/);
	await expect(page.getByText(ipse.vault)).toBeVisible();
	const save = page.getByRole('button', { name: 'Enregistrer' });
	await expect(save).toBeDisabled();
	await page.getByLabel('Fuseau horaire').selectOption('America/Toronto');
	await page.getByLabel('Langue des fiches').selectOption('en');
	await save.click();
	await expect(page.getByRole('status')).toContainText('Réglages enregistrés');
	const toml = readFileSync(join(ipse.vault, '.ipse/vault.toml'), 'utf8');
	expect(toml).toContain('language = "en"');
	expect(toml).toContain('time_zone = "America/Toronto"');
	// The interface keeps the person's chosen language; only the files change.
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Réglages');
	await page.getByRole('link', { name: 'Historique' }).click();
	await expect(page.getByText('Réglages modifiés')).toBeVisible();
});

test('in the desktop app, settings open another memory through the app', async ({ page }) => {
	// What the app runs in its window before the page's own scripts (app/src/main.rs).
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.1.0' };
	});
	await page.goto(ipse.url);
	await openSettings(page);
	await expect(page.getByRole('heading', { name: 'Affichage' })).toBeVisible();
	await expect(page.getByRole('heading', { name: 'Dans ce navigateur' })).toHaveCount(0);
	const other = page.getByRole('link', { name: 'Ouvrir ou créer une autre mémoire' });
	await expect(other).toHaveAttribute('href', '/app/switch');
	// The app answers that address itself; a full navigation, not the interface's router.
	await expect(other).toHaveAttribute('data-sveltekit-reload', '');
});

test('in the desktop app, settings say what runs in the background and change it through the app', async ({ page }) => {
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.2.0' };
	});
	// The app answers its own address: here, the test plays the app, and the window stays.
	const asked: string[] = [];
	await page.route('**/app/settings?*', async (route) => {
		const url = new URL(route.request().url());
		asked.push(url.search);
		await route.fulfill({ status: 204 });
		await page.evaluate((search) => {
			const on = new URLSearchParams(search);
			const settings = window.ipseApp!.settings!;
			if (on.has('notifications')) settings.notifications = on.get('notifications') === 'on';
			if (on.has('start')) settings.start = on.get('start') === 'on';
			window.dispatchEvent(new Event('ipse-app-settings'));
		}, url.search);
	});
	await page.goto(ipse.url);
	await openSettings(page);
	await expect(page.getByRole('heading', { name: 'En arrière-plan' })).toBeVisible();
	const notifications = page.getByRole('checkbox', { name: /^Me prévenir/ });
	const start = page.getByRole('checkbox', { name: /^Ouvrir Ipse au démarrage/ });
	// Until the app gives its settings, nothing can be changed.
	await expect(notifications).toBeDisabled();

	// What the app runs once the page has loaded (app/src/prefs.rs).
	await page.evaluate(() => {
		window.ipseApp!.settings = { notifications: true, start: false };
		window.dispatchEvent(new Event('ipse-app-settings'));
	});
	await expect(notifications).toBeChecked();
	await expect(start).not.toBeChecked();

	await start.check();
	await expect(start).toBeChecked();
	await notifications.uncheck();
	await expect(notifications).not.toBeChecked();
	// The test ends once the app has answered, not while its answer is still on its way.
	await expect.poll(() => page.evaluate(() => window.ipseApp!.settings!.notifications)).toBe(false);
	expect(asked).toEqual(['?start=on', '?notifications=off']);
});

test('in a browser, nothing of the app shows', async ({ page }) => {
	await page.goto(ipse.url);
	await openSettings(page);
	await expect(page.getByRole('heading', { name: 'Dans ce navigateur' })).toBeVisible();
	await expect(page.getByRole('link', { name: 'Ouvrir ou créer une autre mémoire' })).toHaveCount(0);
	await expect(page.getByRole('heading', { name: 'En arrière-plan' })).toHaveCount(0);
});

test('in the desktop app, the interface is not selected or dragged, what one copies is', async ({ page }) => {
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.2.0' };
	});
	await page.goto(ipse.url);
	await expect(page.locator('html')).toHaveAttribute('data-app', '');
	// What a triple click selects: WebKit computes `auto` under a body that is not
	// selectable where Chromium computes `none`, so the selection itself is checked.
	const selected = async (selector: string) => {
		await page.evaluate(() => getSelection()?.removeAllRanges());
		await page.locator(selector).first().click({ clickCount: 3 });
		return page.evaluate(() => getSelection()?.toString().trim() ?? '');
	};
	expect(await selected('h1')).toBe('');
	await openSettings(page);
	// The home page has a copy box too (first steps): wait for the settings' own.
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Réglages');
	expect(await selected('h1')).toBe('');
	expect(await selected('section[aria-labelledby="memory"] .copy pre')).not.toBe('');
	// Dragging a link out of the window does not start.
	const dragged = await page.locator('nav a').first().evaluate((el) => {
		const event = new DragEvent('dragstart', { bubbles: true, cancelable: true });
		el.dispatchEvent(event);
		return event.defaultPrevented;
	});
	expect(dragged).toBe(true);
});

test('in a browser, text is selected as on any page', async ({ page }) => {
	await page.goto(ipse.url);
	await expect(page.locator('html')).not.toHaveAttribute('data-app');
	expect(await page.locator('h1').first().evaluate((el) => getComputedStyle(el).userSelect)).not.toBe('none');
});

test('the menu under the owner\'s name: their file, the settings, from the keyboard too', async ({ page }) => {
	await page.goto(ipse.url);
	const button = page.getByRole('button', { name: /^Mémoire de Inès Roux/ });
	await expect(button).toHaveAttribute('aria-haspopup', 'menu');
	await button.focus();
	await page.keyboard.press('ArrowDown');
	const menu = page.getByRole('menu');
	await expect(menu.getByRole('menuitem')).toHaveText(['Votre fiche', 'Réglages', 'Comment ça marche']);
	await expect(menu.getByRole('menuitem', { name: 'Votre fiche' })).toBeFocused();
	await page.keyboard.press('ArrowDown');
	await expect(menu.getByRole('menuitem', { name: 'Réglages' })).toBeFocused();
	await page.keyboard.press('Escape');
	await expect(menu).toBeHidden();
	await expect(button).toBeFocused();
	// A click elsewhere closes it; the first item opens the owner's file.
	await button.click();
	await page.mouse.click(700, 400);
	await expect(menu).toBeHidden();
	await button.click();
	await menu.getByRole('menuitem', { name: 'Votre fiche' }).click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText('Inès Roux');
	// Réglages left the rail.
	await expect(page.getByRole('navigation', { name: 'Sections' }).getByRole('link', { name: 'Réglages' })).toHaveCount(0);
});

test('in the app, the menu also opens another memory', async ({ page }) => {
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.2.0' };
	});
	await page.goto(ipse.url);
	await page.getByRole('button', { name: /^Mémoire de/ }).click();
	await expect(page.getByRole('menuitem')).toHaveText(['Votre fiche', 'Réglages', 'Comment ça marche', 'Ouvrir ou créer une autre mémoire']);
	await expect(page.getByRole('menuitem', { name: 'Ouvrir ou créer une autre mémoire' })).toHaveAttribute('href', '/app/switch');
});

test('in the desktop app, a memory on a server says where it is, and that http is not encrypted', async ({ page }) => {
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.5.1' };
	});
	// Served by `ipse serve` on another machine (issue #317).
	await page.route('**/api/app', async (route) => {
		const answer = await route.fetch();
		await route.fulfill({ response: answer, json: { ...(await answer.json()), served: true } });
	});
	await page.goto(ipse.url);
	const host = new URL(ipse.url).host;
	const where = page.getByTestId('on-server');
	await expect(where).toContainText(`Sur ${host}`);
	await expect(where).toContainText('http, non chiffré');
	await openSettings(page);
	await expect(page.getByTestId('where')).toContainText(`Sur un autre appareil, ${host}`);
	await expect(page.getByTestId('where')).toContainText('passent en clair sur le réseau');
	await expect(page.getByText('c’est lui qui synchronise vos sources')).toBeVisible();
});

test('a memory on this computer, or in a browser, says nothing of a server', async ({ page }) => {
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.5.1' };
	});
	await page.goto(ipse.url);
	await openSettings(page);
	await expect(page.getByTestId('where')).toHaveCount(0);
	await expect(page.getByTestId('on-server')).toHaveCount(0);
});

test('export the memory as a .zip: the browser downloads it, and the guide says how to back up', async ({ page }) => {
	await page.goto(ipse.url);
	await openSettings(page);
	const exporting = page.getByTestId('export');
	const download = page.waitForEvent('download');
	await exporting.getByRole('button', { name: 'Exporter en .zip' }).click();
	const file = await download;
	expect(file.suggestedFilename()).toMatch(/^Ipse[ _]\d{4}-\d{2}-\d{2}\.zip$/);
	const saved = await file.path();
	expect(readFileSync(saved).subarray(0, 2).toString()).toBe('PK');
	await expect(exporting.getByTestId('export-outcome')).toContainText(/Ipse \d{4}-\d{2}-\d{2}\.zip \([\d,]+ (ko|Mo)\) : votre navigateur l’enregistre/);
	await expect(exporting.getByRole('link', { name: 'Comment sauvegarder votre mémoire' })).toHaveAttribute('href', /install\.md#back-up-your-memory$/);
});

test('in the desktop app, the export says where its save dialog put it', async ({ page }) => {
	await page.addInitScript(() => {
		window.ipseApp = { version: '0.5.1' };
	});
	await page.goto(ipse.url);
	await openSettings(page);
	const exporting = page.getByTestId('export');
	const download = page.waitForEvent('download');
	await exporting.getByRole('button', { name: 'Exporter en .zip' }).click();
	await download;
	await expect(exporting.getByTestId('export-outcome')).not.toContainText('navigateur');
	// What the app runs once the person chose where (app/src/main.rs).
	await page.evaluate(() => {
		window.ipseApp!.saved = { path: '/Users/ines/Sauvegardes/Ipse.zip' };
		window.dispatchEvent(new Event('ipse-app-saved'));
	});
	await expect(exporting.getByTestId('export-outcome')).toContainText('Enregistré dans /Users/ines/Sauvegardes/Ipse.zip');
});
