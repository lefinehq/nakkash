#!/usr/bin/env bash
# Prints the run summary of the publish job of .github/workflows/site-deploy.yml, from publish.mjs's outputs and the
# job's status, all passed in the environment. Only a version that went live here comes with a rollback command.
set -euo pipefail

commit="[\`${COMMIT:0:12}\`]($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/commit/$COMMIT)"

if [ "${RESULT:-}" = stale ]; then
  echo "### Site deploy: not deployed, development moved on"
  echo
  echo "- Commit: $commit. \`development\` is at [\`${HEAD:0:12}\`]($GITHUB_SERVER_URL/$GITHUB_REPOSITORY/commit/$HEAD) now, whose own run deploys it."
  echo "- Still serving: version \`$PREVIOUS\`. The live site was not checked."
  if [ -n "${UPLOADED:-}" ]; then echo "- Version \`$UPLOADED\` was uploaded and gets no traffic."; fi
  exit 0
fi

echo "### Site deploy: $OUTCOME"
echo
echo "- Commit: $commit"
echo "- Site: $SITE_ORIGIN/ ([release.json]($SITE_ORIGIN/release.json))"
case "${RESULT:-}" in
  already-live) echo "- Already live as version \`$VERSION\`; nothing published." ;;
  published)
    echo "- Worker \`nakkash-site\` version: \`$VERSION\` (was \`${PREVIOUS:-none}\`)"
    if [[ "$PREVIOUS" =~ ^[0-9a-f-]{36}$ ]]; then
      echo
      echo "To put the previous version back, only while this one is still live, from \`site/deploy\` with the deploy secrets set:"
      echo
      echo "    node rollback.mjs --from $VERSION --to $PREVIOUS --reason \"<why>\""
    fi
    ;;
  *) echo "- Publishing failed; the log of the Publish step says how far it got." ;;
esac
