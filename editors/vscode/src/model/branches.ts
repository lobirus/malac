// A conversation as a tree: which of its points `/tree`, `/rewind` and
// `/fork` offer, and how they read in a picker.

import type { Point } from "../protocol";
import { truncate } from "./format";
import { firstLine } from "./store";

export type Branch = "tree" | "rewind" | "fork";

export interface PointItem {
  label: string;
  description?: string;
  /** Selected when the picker opens. */
  active: boolean;
  point: Point;
}

export const BRANCH_TITLES: Record<Branch, { title: string; placeholder: string }> = {
  tree: { title: "Conversation tree", placeholder: "Continue from any point, on every branch" },
  rewind: { title: "Rewind", placeholder: "Go back to before one of your prompts" },
  fork: { title: "Fork", placeholder: "Continue from a point in a new tab" },
};

const ICONS: Record<Point["kind"], string> = {
  prompt: "$(chevron-right)",
  answer: "$(comment)",
  stopped: "$(debug-stop)",
  compaction: "$(fold)",
};

export function pointItems(points: Point[], branch: Branch): PointItem[] {
  const current = points.filter((p) => p.current);
  const rows =
    branch === "tree"
      ? treeRows(points)
      : current.filter((p) => (branch === "rewind" ? p.kind === "prompt" : p.after !== null)).map((point) => ({ point, depth: 0 }));
  const latest = rows.filter((row) => row.point.current).at(-1);
  return rows.map((row) => ({
    label: `${"    ".repeat(row.depth)}${ICONS[row.point.kind]} ${truncate(firstLine(row.point.text), 100) || (row.point.kind === "prompt" ? "Attachments" : "Stopped")}`,
    description: row.point === current.at(-1) ? "here" : undefined,
    active: row === latest,
    point: row.point,
  }));
}

/**
 * Depth first. Where a conversation branched, the branches left behind come
 * first and are indented, so the one in use reads straight down.
 */
function treeRows(points: Point[]): { point: Point; depth: number }[] {
  const rows: { point: Point; depth: number }[] = [];
  const next: { point: Point; depth: number }[] = [];
  const queue = (parent: number | null, depth: number) => {
    const children = points.filter((p) => p.parent === parent).sort((a, b) => Number(b.current) - Number(a.current));
    // Popped last to first.
    children.forEach((point, index) => next.push({ point, depth: depth + Number(index > 0) }));
  };
  queue(null, 0);
  for (let row = next.pop(); row; row = next.pop()) {
    rows.push(row);
    queue(row.point.entry, row.depth);
  }
  return rows;
}
