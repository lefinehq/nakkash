/**
 * `llms.txt`: the site's map for language models, a Markdown list of
 * links with what each holds. It is generated from what the site itself is built from, so
 * it cannot drift from it: the agent skills in `skills/`, each with the
 * description its `SKILL.md` declares, then every page in sidebar order,
 * one section per sidebar group, each with the description its page has.
 * The plans and research notes go under `Optional`, the section a reader
 * short of context may skip.
 *
 * Server-side only, called when the site is built.
 */
import { readFileSync, readdirSync } from "node:fs";
import { loadDocs } from "./docs";
import { abs, exists, sourceUrl } from "./repo";
import { site } from "../../site.config";

/** The sidebar group whose pages are `Optional` in `llms.txt`. */
const OPTIONAL_GROUP = "Plans";

/** The page an agent's operator starts from, linked before the lists. */
const START = "/docs/guide/for-agents/";

type Skill = { name: string; description: string; path: string };

/** A frontmatter field of a `SKILL.md`: one `key: value` line. */
function field(frontmatter: string, key: string): string | undefined {
  return frontmatter
    .split("\n")
    .find((line) => line.startsWith(`${key}: `))
    ?.slice(key.length + 2)
    .trim();
}

/** The agent skills in `skills/`, by folder name. */
function skills(): Skill[] {
  return readdirSync(abs("skills"), { withFileTypes: true })
    .filter((entry) => entry.isDirectory() && exists(`skills/${entry.name}/SKILL.md`))
    .map((entry) => entry.name)
    .sort()
    .map((name) => {
      const path = `skills/${name}/SKILL.md`;
      const text = readFileSync(abs(path), "utf8");
      const frontmatter = /^---\n([\s\S]*?)\n---\n/.exec(text)?.[1];
      const description = frontmatter && field(frontmatter, "description");
      if (field(frontmatter ?? "", "name") !== name || !description) {
        throw new Error(`${path}: frontmatter needs \`name: ${name}\` and a description`);
      }
      return { name, description, path };
    });
}

/** One list entry: a link and what is behind it. */
const entry = (title: string, url: string, description: string) =>
  `- [${title}](${url})${description ? `: ${description}` : ""}`;

/** The text of `llms.txt`. */
export async function llmsTxt(): Promise<string> {
  const { byRoute, nav } = await loadDocs();
  const url = (route: string) => `${site.origin}${route}`;
  const start = byRoute.get(START);
  if (!start) throw new Error(`llms.txt: ${START} is not a page`);

  const lines = [
    `# ${site.name}`,
    "",
    `> ${site.tagline}`,
    "",
    `Start with [${start.title}](${url(START)}): ${start.description}`,
    "",
    "## Agent skills",
    "",
    ...skills().map((s) => entry(s.name, sourceUrl(s.path), s.description)),
  ];
  const groups = [
    ...nav.filter((g) => g.title !== OPTIONAL_GROUP),
    ...nav.filter((g) => g.title === OPTIONAL_GROUP).map((g) => ({ ...g, title: "Optional" })),
  ];
  for (const group of groups) {
    lines.push("", `## ${group.title}`, "");
    for (const item of group.items) {
      lines.push(entry(item.title, url(item.route), byRoute.get(item.route)?.description ?? ""));
    }
  }
  return `${lines.join("\n")}\n`;
}
