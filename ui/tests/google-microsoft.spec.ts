// Google and Microsoft accounts on the Sources screen (issue #271): the cards show only
// when this copy of Ipse has the provider's app, the button opens the provider's page
// with a PKCE challenge, and the browser coming back to this computer ends the wait.
// The provider itself is not reached: the test comes back as a person who refused.
import { expect, test } from '@playwright/test';
import { startIpse, type Running } from './ipse.ts';

let ipse: Running;
const APP = {
	IPSE_GOOGLE_CLIENT_ID: 'test-app.apps.googleusercontent.com',
	IPSE_GOOGLE_CLIENT_SECRET: 'test-not-secret',
	// The page Ipse opens goes nowhere on a test machine.
	BROWSER: 'true'
};

test.afterEach(() => {
	ipse?.stop();
	for (const key of Object.keys(APP)) delete process.env[key];
});

test('without the provider’s app, no card', async ({ page }) => {
	ipse = await startIpse('Inès Roux', 'fr');
	await page.goto(ipse.url);
	await page.goto(`${ipse.origin}/sources`);
	await expect(page.getByRole('link', { name: /Un compte d’agendas et de contacts/ })).toBeVisible();
	await expect(page.getByRole('link', { name: /^Google/ })).toHaveCount(0);
	await expect(page.getByRole('link', { name: /^Microsoft/ })).toHaveCount(0);
});

test('sign in to Google, then come back having refused', async ({ page }) => {
	test.skip(process.platform !== 'linux', 'the provider’s page would open in this machine’s browser');
	Object.assign(process.env, APP);
	ipse = await startIpse('Inès Roux', 'fr');
	await page.goto(ipse.url);
	await page.goto(`${ipse.origin}/sources`);
	await expect(page.getByRole('link', { name: /^Microsoft/ })).toHaveCount(0);
	await page.getByRole('link', { name: /^Google/ }).click();
	const section = page.getByRole('region', { name: 'Connecter un compte Google' });
	await expect(section).toContainText('Ipse ne voit jamais votre mot de passe');
	await section.getByRole('button', { name: 'Se connecter avec Google' }).click();

	await expect(page.getByRole('status')).toContainText('Terminez la connexion dans votre navigateur');
	const link = page.getByRole('status').getByRole('link', { name: 'Ouvrez la page de connexion' });
	const address = new URL((await link.getAttribute('href')) ?? '');
	expect(address.origin).toBe('https://accounts.google.com');
	const asked = address.searchParams;
	expect(asked.get('client_id')).toBe(APP.IPSE_GOOGLE_CLIENT_ID);
	expect(asked.get('code_challenge_method')).toBe('S256');
	expect(asked.get('scope')).toContain('calendar.readonly');
	expect(asked.get('scope')).toContain('contacts.readonly');
	const back = asked.get('redirect_uri') ?? '';
	expect(back).toMatch(/^http:\/\/127\.0\.0\.1:\d+\/$/);

	// A wrong state is not the answer: Ipse keeps waiting.
	expect((await fetch(`${back}?state=wrong&code=x`)).status).toBe(404);
	const refused = await fetch(`${back}?state=${asked.get('state')}&error=access_denied`);
	expect(await refused.text()).toContain('La connexion a été annulée');
	await expect(page.getByRole('status')).toHaveText('La connexion a été annulée : Ipse n’a pas accès au compte.');
	await expect(section.getByRole('button', { name: 'Se connecter avec Google' })).toBeEnabled();
});
