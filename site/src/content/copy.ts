/**
 * The landing's fixed words. They stay short on purpose (`site/DESIGN.md`:
 * under 350 on the page, 45 on the first screen, no digits outside the
 * numbers ledger); `scripts/check-site.mjs` counts them on every build.
 */

export const hero = {
  title: "Motion graphics your agent can edit",
  sub: "Open-source, in Rust. Agents write small scene files, run a check, render natively.",
};

export const madeWith = {
  label: "Made with nakkash",
  title: "Each film is rendered from a scene file in the repository.",
};

export const install = {
  label: "Install",
  title: "Build it from source, then give your agent the skill.",
  commands: [
    "git clone https://github.com/lefinehq/nakkash.git",
    "cargo build --release --locked -p nakkash-cli",
    "nakkash skill install",
  ],
};

