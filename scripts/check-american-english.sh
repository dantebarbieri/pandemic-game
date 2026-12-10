#!/usr/bin/env bash
# Fails when common British spellings appear outside vendored and generated files.
# The project uses American English. `RequestCancelled` is still read from old replay
# bundles, and `aria-labelledby` is an HTML attribute, so those lines are allowed.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
pattern='colour|behaviour|centre|favour|neighbour|licence|defence|offence|whilst|amongst|catalogue|towards|cancell(ed|ing)|travell(ed|ing|er)|modell(ed|ing)|labell(ed|ing)|levell(ed|ing)|signall(ed|ing)|\bgrey|(initiali|seriali|normali|optimi|memoi|recogni|organi|reali|randomi|summari|prioriti|customi|visuali|synchroni|authori|categori|minimi|maximi|finali|standardi|saniti|locali|penali|rasteri)s(e|ed|es|ing|ation)\b|analys(e|ed|ing)\b|\bmaths\b|judgement|artefact|programme'
hits=$(git grep -nIiE "$pattern" -- . ':!frontend/vendor' ':!pandemic-core/src/data.rs' ':!*.lock' ':!frontend/pnpm-lock.yaml' ':!scripts/check-american-english.sh' \
	| grep -v 'RequestCancelled' | grep -v 'aria-labelledby' || true)
if [ -n "$hits" ]; then
	echo "British spellings found; use American English:"
	echo "$hits"
	exit 1
fi
echo "No British spellings found."