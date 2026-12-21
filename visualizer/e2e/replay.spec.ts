import { expect, test } from "@playwright/test";

test("renders a keyboard-accessible terminal replay summary", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Reversi replay visualizer" })).toBeVisible();
  await expect(page.getByText("Completed terminal replay")).toHaveCount(0);
  await page.getByRole("button", { name: "Final state" }).click();
  await expect(page.getByText("The match has ended.", { exact: true })).toBeVisible();
  await expect(page.getByRole("button", { name: "Initial state" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Next turn" })).toBeVisible();
  await expect(page.getByText(/Score/)).toBeVisible();
});

test("discovers and replays a public completed match without private requests or run controls", async ({ page }) => {
  const base = "https://ai-arena-staging-p4ml.onrender.com";
  const match = { match_id: "match-a2471327-1111-4111-8111-111111111111", selected_run_id: "selected-run", lifecycle_state: "completed", completed_at: "2026-09-15T01:02:03Z", participants: [{ player_id: "black", display_name: "hoge1", ai_submission_id: "e651021e-1111-4111-8111-111111111111" }, { player_id: "white", display_name: "hoge2", ai_submission_id: "revision-white" }], game: { game_id: "reversi", game_version: "1.0.0", ruleset_version: "standard" } };
  const board = Array.from({ length: 8 }, (_, row) => Array.from({ length: 8 }, (_, col) => (row === 3 && col === 3) || (row === 4 && col === 4) ? "white" : (row === 3 && col === 4) || (row === 4 && col === 3) ? "black" : "empty"));
  const seen: string[] = [];
  page.on("request", (request) => {
    const url = request.url();
    if (new URL(url).origin === base) {
      seen.push(url);
    }
  });
  await page.route(`${base}/**`, async (route) => {
    const path = new URL(route.request().url()).pathname;
    const body = path.endsWith("/matches") ? { pagination: { page: 1, limit: 20, total: 1, total_pages: 1 }, available_ruleset_versions: ["standard", "alternate"], items: [match] }
      : path.endsWith("/state") ? { selected_run_id: "selected-run", lifecycle_state: "completed", completed_at: match.completed_at, participants: match.participants, availability: "available", retry_after_ms: 0, public_state: { completed: true, current_player: null, scores: { black: 2, white: 2 }, board } }
        : path.endsWith("/replay") ? { availability: "available", format: "reversi/replay", version: "1", payload: { board_size: 8, ruleset: "standard", opening: [{ position: { row: 3, col: 3 }, disc: "white" }, { position: { row: 3, col: 4 }, disc: "black" }, { position: { row: 4, col: 3 }, disc: "black" }, { position: { row: 4, col: 4 }, disc: "white" }], turns: [] } }
          : match;
    await route.fulfill({ contentType: "application/json", body: JSON.stringify(body) });
  });
  await page.goto("/");
  await page.getByLabel("Public API base").selectOption("stg");
  await expect(page.getByLabel("Reversi ruleset")).toHaveText(/All available rulesets.*standard.*alternate/);
  await expect(page.getByLabel("Completed Reversi match")).toHaveText(/match-a2471327.*2026-09-15/);
  await page.getByLabel("Completed Reversi match").selectOption(match.match_id);
  await expect.poll(() => new URL(page.url()).searchParams.get("match")).toBe(match.match_id);
  await expect.poll(() => new URL(page.url()).searchParams.get("api")).toBe(base);
  await expect(page.getByText("black (hoge1:e651021e) 2")).toBeVisible();
  await expect(page.getByText("white (hoge2:revision-white) 2")).toBeVisible();
  expect(seen).toHaveLength(5);
  expect(new URL(seen[0]).searchParams).toMatchObject({});
  expect(seen[0]).toContain("game_id=reversi");
  expect(seen[0]).toContain("game_version_major=1");
  expect(seen.every((url) => url.includes("/api/v1-alpha/public/matches") && !url.includes("operator") && !url.includes("artifact"))).toBe(true);
  await expect(page.getByText(/run/i)).not.toBeVisible();
});

test("changes ruleset through the URL and clears a stale match", async ({ page }) => {
  const base = "https://ai-arena-staging-p4ml.onrender.com";
  const seen: string[] = [];
  await page.route(`${base}/**`, async (route) => {
    seen.push(route.request().url());
    await route.fulfill({ contentType: "application/json", body: JSON.stringify({ pagination: { page: 1, limit: 20, total: 0, total_pages: 0 }, available_ruleset_versions: ["standard", "alternate"], items: [] }) });
  });
  await page.goto(`/?api=${encodeURIComponent(base)}&ruleset=standard&match=stale-match`);
  await expect(page.getByLabel("Reversi ruleset")).toHaveValue("standard");
  await page.getByLabel("Reversi ruleset").selectOption("alternate");
  await expect.poll(() => new URL(page.url()).searchParams.get("ruleset")).toBe("alternate");
  await expect.poll(() => new URL(page.url()).searchParams.get("match")).toBeNull();
  await expect.poll(() => seen.some((url) => new URL(url).searchParams.get("ruleset_version") === "alternate")).toBe(true);
});

test("does not load a match for an unavailable ruleset deep link", async ({ page }) => {
  const base = "https://ai-arena-staging-p4ml.onrender.com";
  const requests: string[] = [];
  await page.route(`${base}/**`, async (route) => {
    requests.push(new URL(route.request().url()).pathname);
    await route.fulfill({ contentType: "application/json", body: JSON.stringify({ pagination: { page: 1, limit: 20, total: 0, total_pages: 0 }, available_ruleset_versions: ["standard"], items: [] }) });
  });
  await page.goto(`/?api=${encodeURIComponent(base)}&ruleset=retired&match=match-hidden`);
  await expect(page.getByText("Ruleset retired is unavailable for this Reversi scope.")).toBeVisible();
  expect(requests).toHaveLength(1);
});
