import assert from "node:assert/strict";
import { test } from "node:test";
import { Branch, pointItems } from "../src/model/branches";
import type { Point } from "../src/protocol";

const point = (entry: number, parent: number | null, kind: Point["kind"], current = true): Point => ({
  entry,
  kind,
  text: kind === "stopped" ? "" : `p${entry}`,
  after: kind !== "prompt" ? entry : entry ? entry - 1 : null,
  parent,
  current,
});

const points = [point(0, null, "prompt"), point(1, 0, "answer"), point(2, 1, "prompt", false), point(3, 2, "stopped", false), point(4, 1, "prompt"), point(5, 4, "answer")];
const labels = (branch: Branch) => pointItems(points, branch).map((item) => item.label);

test("the tree indents the branches left behind; the one in use reads straight down", () => {
  assert.deepEqual(labels("tree"), ["$(chevron-right) p0", "$(comment) p1", "    $(chevron-right) p2", "    $(debug-stop) Stopped", "$(chevron-right) p4", "$(comment) p5"]);
  assert.deepEqual(pointItems(points, "tree").map((item) => item.description).at(-1), "here");
});

test("rewinding offers the branch's prompts, forking its points but the start", () => {
  assert.deepEqual(labels("rewind"), ["$(chevron-right) p0", "$(chevron-right) p4"]);
  assert.deepEqual(labels("fork"), ["$(comment) p1", "$(chevron-right) p4", "$(comment) p5"]);
  assert.deepEqual(pointItems(points, "rewind").map((item) => item.active), [false, true], "the latest is selected");
  assert.deepEqual(pointItems([], "tree"), []);
});
