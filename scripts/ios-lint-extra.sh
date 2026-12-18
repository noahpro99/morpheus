#!/usr/bin/env bash
# The SwiftLint rules CI runs through SourceKit (the Linux SwiftLint skips them), approximated with grep so `just ios-check` catches them:
#   statement_position       `else` / `catch` on a line of its own after a `}`
#   accessibility_trait_for_button  a `.onTapGesture` view with no `.isButton` / `.isLink` within the next 10 lines
#   accessibility_label_for_image   an `Image(` with no accessibility modifier within the next 14 lines
# Some false positives are fine: end the line with `// lint-ok` to accept one.
set -euo pipefail
cd "$(dirname "$0")/../apps/ios"
files=$(find Morpheus MorpheusUITests -name '*.swift')
bad=0
for f in $files; do
    out=$(awk -v F="$f" '
        { line[NR] = $0 }
        END {
            for (n = 1; n <= NR; n++) {
                l = line[n]
                if (l ~ /lint-ok/) continue
                if (l ~ /^[ \t]*(else|catch)\>/ && n > 1 && line[n-1] ~ /\}[ \t]*$/) print F ":" n ": else/catch must be on the same line as the closing brace"
                if (l ~ /\.onTapGesture/) {
                    ok = 0
                    for (k = (n > 6 ? n - 6 : 1); k <= n + 10 && k <= NR; k++) if (line[k] ~ /isButton|isLink/) ok = 1
                    if (!ok) print F ":" n ": a view with a tap gesture needs .accessibilityAddTraits(.isButton)"
                }
                if (l ~ /(^|[^A-Za-z])Image\(/ && l !~ /UIImage\(/) {
                    ok = 0
                    for (k = n; k <= n + 14 && k <= NR; k++) if (line[k] ~ /accessibility/) ok = 1
                    if (!ok) print F ":" n ": an Image needs an accessibility label or .accessibilityHidden(true)"
                }
            }
        }' "$f")
    if [ -n "$out" ]; then echo "$out"; bad=1; fi
done
# The Xcode build compiles the UniFFI bindings in the same module as the app (xtool keeps them apart), so a type the app declares with the name of a
# generated one is "an invalid redeclaration" only there: caught here.
gen=build/xtool/gen/morpheus_ffi.swift
if [ -f "$gen" ]; then
    mine=$(grep -h -o -E "^(public |private |fileprivate |final )*(struct|class|enum|protocol|actor|typealias) [A-Za-z0-9_]+" Morpheus/*.swift | awk "{print \$NF}" | sort -u)
    theirs=$(grep -h -o -E "^(public |fileprivate )*(struct|class|enum|protocol|actor|typealias) [A-Za-z0-9_]+" "$gen" | awk "{print \$NF}" | sort -u)
    clash=$(comm -12 <(echo "$mine") <(echo "$theirs"))
    if [ -n "$clash" ]; then echo "a type has the name of a generated binding (an invalid redeclaration in the Xcode build): $clash"; bad=1; fi
fi
exit $bad
