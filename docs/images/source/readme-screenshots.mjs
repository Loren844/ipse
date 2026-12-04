// Takes the README's screenshots (docs/images/*.png and review.gif) from the interface as
// it is now, on the demo memory, in English and the light theme. Build `ipse` first
// (`cargo build -p ipse`, or set IPSE_BIN), then run from ui/, after npm ci:
//   node ../docs/images/source/readme-screenshots.mjs
// The GIF needs ffmpeg on the PATH.
import { spawn, execFileSync } from "node:child_process";
import { mkdtempSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";

// Playwright comes from ui/, where this runs.
const { chromium } = createRequire(join(process.cwd(), "package.json"))(
  "playwright",
);

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "..");
const exe = process.platform === "win32" ? "ipse.exe" : "ipse";
const IPSE =
  process.env.IPSE_BIN ?? resolve(here, "../../../target/debug", exe);
const size = { width: 1200, height: 800 };

// A demo memory of its own, with a home of its own: nothing of this computer's.
const dir = mkdtempSync(join(tmpdir(), "ipse-readme-"));
const vault = join(dir, "memory");
const home = join(dir, "home");
mkdirSync(home);
execFileSync(IPSE, [
  "init",
  vault,
  "--demo",
  "--language",
  "en",
  "--time-zone",
  "Europe/Paris",
]);
const child = spawn(IPSE, ["ui", "--no-open", "--vault", vault], {
  stdio: ["ignore", "pipe", "inherit"],
  env: {
    ...process.env,
    HOME: home,
    USERPROFILE: home,
    IPSE_DISK_ENCRYPTION: "on",
  },
});
const url = await new Promise((ok, fail) => {
  let seen = "";
  child.stdout.on("data", (chunk) => {
    seen += chunk.toString();
    const found = seen.match(
      /http:\/\/127\.0\.0\.1:\d+\/login\?code=[0-9a-f]+/,
    );
    if (found) ok(found[0]);
  });
  child.on("exit", () => fail(new Error(`ipse ui stopped: ${seen}`)));
});
const origin = new URL(url).origin;

/** The id of the file at `path` in the memory, from its front matter. */
const idOf = (path) =>
  readFileSync(join(vault, path), "utf8")
    .match(/^id: (.+)$/m)[1]
    .trim();

// A pointer drawn in the page, since a recording does not show the system's.
const pointer = `(() => {
	const dot = document.createElement('div');
	dot.style.cssText = 'position:fixed;z-index:99999;pointer-events:none;width:18px;height:18px;left:-40px;top:-40px;' +
		'background:url("data:image/svg+xml,' + encodeURIComponent('<svg xmlns=\\'http://www.w3.org/2000/svg\\' viewBox=\\'0 0 18 18\\'><path d=\\'M2 1l12 9-5 1 3 6-2 1-3-6-4 4z\\' fill=\\'#231d1e\\' stroke=\\'#fff\\' stroke-width=\\'1\\'/></svg>') + '") no-repeat';
	addEventListener('mousemove', (e) => { dot.style.left = e.clientX + 'px'; dot.style.top = e.clientY + 'px'; }, true);
	addEventListener('DOMContentLoaded', () => document.body.append(dot));
})()`;

const browser = await chromium.launch(
  process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : {},
);
try {
  const context = await browser.newContext({
    viewport: size,
    colorScheme: "light",
    locale: "en-US",
    reducedMotion: "reduce",
  });
  const page = await context.newPage();
  await page.goto(url);
  await page.waitForLoadState("networkidle");
  // The first visit's hints and the demo's notice are put away, as after a few days of use.
  const dismiss = async (on) => {
    for (const name of ["Got it", "Hide"]) {
      for (const button of await on
        .getByRole("main")
        .getByRole("button", { name, exact: true })
        .all())
        await button.click().catch(() => {});
    }
    await on.waitForTimeout(300);
  };
  const shot = async (path, name) => {
    await page.goto(origin + path);
    await page.waitForLoadState("networkidle");
    await dismiss(page);
    await page.waitForTimeout(600);
    await page.screenshot({ path: join(out, name) });
    console.log(name);
  };
  await shot("/", "home.png");
  await shot("/agenda?view=month", "month.png");
  await shot("/agenda?view=years", "timeline.png");
  await shot(`/around?id=${idOf("people/maya-taylor.md")}`, "around.png");
  await shot("/ais", "ais.png");

  // The review inbox: open a proposal, accept it, then undo it. Frames are taken one after
  // the other while it plays, then made into a GIF by ffmpeg.
  const frames = join(dir, "frames");
  mkdirSync(frames);
  const recording = await browser.newContext({
    storageState: await context.storageState(),
    viewport: size,
    colorScheme: "light",
    locale: "en-US",
  });
  await recording.addInitScript(pointer);
  const movie = await recording.newPage();
  await movie.goto(origin + "/");
  await movie.waitForLoadState("networkidle");
  let filming = true;
  let count = 0;
  const startedAt = Date.now();
  const film = (async () => {
    while (filming) {
      const name = join(frames, `${String(count).padStart(4, "0")}.png`);
      await movie
        .screenshot({ path: name, animations: "allow" })
        .catch(() => {});
      count++;
    }
  })();
  await movie.mouse.move(1000, 650);
  await movie.waitForTimeout(1500);
  const click = async (locator) => {
    const box = await locator.boundingBox();
    await movie.mouse.move(box.x + box.width / 2, box.y + box.height / 2, {
      steps: 25,
    });
    await movie.waitForTimeout(400);
    await locator.click();
  };
  await click(movie.getByRole("link", { name: /Review them/ }));
  await movie.waitForLoadState("networkidle");
  await movie.waitForTimeout(1500);
  await click(movie.getByRole("link", { name: /Aaron/ }).first());
  await movie.waitForLoadState("networkidle");
  await movie.waitForTimeout(1500);
  await click(movie.getByRole("button", { name: "Accept", exact: true }));
  await movie.waitForTimeout(2000);
  await click(movie.getByRole("button", { name: "Undo", exact: true }).last());
  const confirm = movie
    .getByRole("dialog")
    .getByRole("button", { name: /Undo/ });
  if (await confirm.isVisible().catch(() => false)) {
    await movie.waitForTimeout(800);
    await click(confirm);
  }
  await movie.waitForTimeout(800);
  await movie.mouse.move(250, 340, { steps: 25 });
  await movie.waitForTimeout(2500);
  filming = false;
  await film;
  await recording.close();

  const rate = (count / ((Date.now() - startedAt) / 1000)).toFixed(2);
  execFileSync("ffmpeg", [
    "-y",
    "-loglevel",
    "error",
    "-framerate",
    rate,
    "-i",
    join(frames, "%04d.png"),
    "-vf",
    "fps=10,scale=840:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=64:stats_mode=diff[p];[b][p]paletteuse=dither=none:diff_mode=rectangle",
    join(out, "review.gif"),
  ]);
  console.log("review.gif");
} finally {
  await browser.close();
  child.kill();
  rmSync(dir, { recursive: true, force: true });
}
