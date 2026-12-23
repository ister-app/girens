# The guide of Girens

`user/en` and `user/nl` are the guide, one file per chapter, in the order of
the numbers their names start with. The pictures they show
(`user/images/<language>/`) are not kept here: `ci/build-docs.sh` takes them
of the page for a browser for every release, against a test server, and packs
texts and pictures as `girens-docs-<version>.zip`. The site with the
documentation ([ister-app/documentation](https://github.com/ister-app/documentation))
takes that file from the latest release.

A picture is named in a text as `../images/<language>/<name>.png`; the names
are those `web/tests/tour.spec.ts` gives them. The build fails when a text
names a picture that was not taken.

To see the guide with its pictures here:

    TESTDATA_DIR=<a checkout of ister-app/testdata> ci/ister-stack/up.sh
    (cd web && npm run dev) &
    ci/build-docs.sh
