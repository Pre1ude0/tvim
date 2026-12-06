#!/usr/bin/awk -f
# Folds the changelog's sections for a version's pre-releases into the version's own, for
# release.sh to run after a release that followed pre-releases:
#
#   scripts/fold-changelog.awk -v version=1.6.0 CHANGELOG.md
#
# The entries under each heading are kept newest first, the release's own before those of
# its pre-releases, and its compare link starts where the first pre-release's did, so the
# section reads as one release from the one before them.

BEGIN {
    if (version == "") {
        print "fold-changelog: give the version with -v version=..." > "/dev/stderr"
        exit 2
    }
    release = "## [" version "]"
    prerelease = "## [" version "-"
    # the order release-plz's groups come in; any other heading follows them
    split("### Added|### Changed|### Deprecated|### Removed|### Fixed|### Security|### Other", known, "|")
}

/^## \[/ {
    folding = index($0, release) == 1 || index($0, prerelease) == 1
    if (index($0, release) == 1) {
        header = $0
        out[++n] = "\001"
        next
    }
    # newest first, so the last one seen is the first pre-release
    if (folding) {
        first = $0
        next
    }
}

folding && /^### / {
    heading = $0
    if (!(heading in seen)) {
        seen[heading] = 1
        headings[++count] = heading
    }
    next
}

folding {
    if ($0 != "")
        entries[heading] = entries[heading] $0 "\n"
    next
}

{ out[++n] = $0 }

function group(heading) {
    print heading
    print ""
    printf "%s", entries[heading]
    print ""
    done[heading] = 1
}

END {
    # exit in BEGIN still runs END
    if (version == "")
        exit 2
    if (header == "") {
        print "fold-changelog: no section for " version > "/dev/stderr"
        exit 1
    }
    if (match(first, /compare\/[^)]*\.\.\./)) {
        from = substr(first, RSTART, RLENGTH)
        sub(/compare\/[^)]*\.\.\./, from, header)
    }
    for (i = 1; i <= n; i++) {
        if (out[i] != "\001") {
            print out[i]
            continue
        }
        print header
        print ""
        for (k = 1; k in known; k++)
            if (known[k] in seen)
                group(known[k])
        for (k = 1; k <= count; k++)
            if (!(headings[k] in done))
                group(headings[k])
    }
}
