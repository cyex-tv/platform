#!/usr/bin/env bash
# A dump of our schema restores: every migration into one database, a few rows, then the same
# pg_dump and pg_restore the server's backup uses (cyex-tv/infra, backups/) into an empty one.
# pg_restore runs with an empty search_path, so a function that names another of ours without
# `public.` works in production and breaks only here.
#   crates/db/tests/restore.sh <postgres container>
set -euo pipefail
c="${1:?the Postgres container}"
cd "$(dirname "$0")/../migrations"
sql() { docker exec -i "$c" psql -q -v ON_ERROR_STOP=1 -U cyextv -d "$1" "${@:2}"; }

for db in restore_from restore_to; do sql postgres -c "CREATE DATABASE $db"; done
# One transaction each, unless the file opts out, as sqlx runs them.
for f in *.sql; do
    one=(-1)
    ! head -n 1 "$f" | grep -q '^-- no-transaction' || one=()
    sql restore_from "${one[@]}" < "$f" > /dev/null || { echo "$f failed"; exit 1; }
done
sql restore_from <<'SQL'
INSERT INTO accounts (id) VALUES ('00000000-0000-0000-0000-000000000001');
INSERT INTO emotes (id, owner_account_id, name)
VALUES ('00000000-0000-0000-0000-000000000002', '00000000-0000-0000-0000-000000000001', 'PepePoint2');
SQL

docker exec "$c" pg_dump -U cyextv -Fc restore_from \
    | docker exec -i "$c" pg_restore --no-owner --exit-on-error -U cyextv -d restore_to
got=$(sql restore_to -tAc "SELECT name_words || '/' || name_initials FROM emotes")
[ "$got" = "pepe point 2/pp2" ] || { echo "restored emote reads '$got'"; exit 1; }
echo "a dump restores, emotes included"
