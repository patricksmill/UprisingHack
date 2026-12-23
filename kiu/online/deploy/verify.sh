#!/usr/bin/env bash
# Builds the images from this checkout, starts them with throwaway secrets, checks
# them from outside, and removes what it made. Needs Docker with BuildKit and
# Compose 2.20 or newer, and nothing else running for it.
#
#   kiu/online/deploy/verify.sh [--keep]
#
# --keep leaves the containers, images and files, and says how to remove them.
#
# Behind an HTTPS proxy, set HTTPS_PROXY (HTTP_PROXY, NO_PROXY) as usual and
# BUILD_CA_FILE to the proxy's root certificate in PEM. They are used while building
# and are in no image. For a proxy on this computer's own loopback also set
# BUILD_NETWORK=host. Docker itself pulls the base images, so its daemon needs the
# proxy and the root in its own settings.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
online=$(dirname "$here")
repository=$(cd "$online/../.." && pwd)
keep=false
case "${1:-}" in
    "") ;;
    --keep) keep=true ;;
    *) sed -n '2,16p' "${BASH_SOURCE[0]}"; exit 2 ;;
esac

run="verify-$(od -An -N4 -tx4 /dev/urandom | tr -d ' ')"
work=$(mktemp -d "${TMPDIR:-/tmp}/uprising-$run.XXXXXX") || exit 1
project="uprising-$run"
alone="$project-alone"
export UPRISING_VERSION="$run" UPRISING_FILES="$work/files" SERVICE_NAME=rooms.example
# any free port, of this computer only
export SERVICE_PUBLISH=127.0.0.1:0 RELAY_PUBLISH=127.0.0.1:0
export ROOM_A_PUBLISH=127.0.0.1:0 ROOM_B_PUBLISH=127.0.0.1:0
export COMPOSE_PROGRESS=plain

passed=0
failed=0
log="$work/step.log"

compose() {
    docker compose --project-directory "$here" -p "$project" \
        -f "$here/compose.yml" -f "$here/compose.verify.yml" "$@"
}

compose_alone() {
    docker compose --project-directory "$here" -p "$alone" -f "$here/compose.relay.yml" "$@"
}

service() { compose exec -T service uprising-service --config /config/service.toml "$@"; }

checks() { compose run --rm -T --no-deps checks "$@"; }

pass() { passed=$((passed + 1)); echo "PASS  $1"; }

fail() {
    failed=$((failed + 1))
    echo "FAIL  $1"
    tail -n 40 "$log" | sed 's/^/      | /'
}

# step <what> <command...>: runs it, says how it went, and shows what it found.
step() {
    local what=$1
    shift
    if "$@" >"$log" 2>&1; then
        pass "$what"
        grep -E ' received, |^the service was gone|^both had' "$log" | sed 's/^/      /'
        # grep finding nothing is no failure
        return 0
    else
        fail "$what"
        return 1
    fi
}

clean_up() {
    local status=$?
    trap - EXIT
    if [ "$failed" -gt 0 ]; then
        echo
        echo "The containers' last words:"
        compose logs --no-color --tail 40 service relay providers 2>/dev/null
        compose_alone logs --no-color --tail 40 2>/dev/null
    fi
    if $keep; then
        echo
        echo "Kept: projects $project and $alone, images tagged $run, files in $work."
        echo "To remove them: docker compose -p $project down -v; docker compose -p $alone down -v"
        echo "docker image rm uprising-{service,relay,checks}:$run; rm -r $work"
    else
        # only this run's names, nothing else is touched
        compose --profile checks down -v --remove-orphans --timeout 40 >/dev/null 2>&1
        compose_alone down -v --remove-orphans >/dev/null 2>&1
        for image in service relay checks; do
            docker image rm "uprising-$image:$run" >/dev/null 2>&1
        done
        rm -rf -- "$work"
    fi
    echo
    echo "$passed passed, $failed failed"
    if [ "$status" -ne 0 ] || [ "$failed" -gt 0 ]; then
        echo "RESULT: FAIL"
        exit 1
    fi
    echo "RESULT: PASS"
}
trap clean_up EXIT
trap 'exit 130' INT TERM

stop_here() { echo "Nothing after this can work, stopping."; exit 1; }

# --- before anything

tools() {
    docker version && docker compose version && docker buildx version
}
step "Docker, Compose and BuildKit are there" tools || stop_here

build() {
    local image=$1 context=$2 name
    local arguments=()
    for name in HTTP_PROXY HTTPS_PROXY NO_PROXY http_proxy https_proxy no_proxy; do
        # by name only, so the value is on no command line
        [ -n "${!name:-}" ] && arguments+=(--build-arg "$name")
    done
    if [ -n "${BUILD_CA_FILE:-}" ]; then
        arguments+=(--secret "id=build_ca,src=$BUILD_CA_FILE")
    fi
    [ -n "${BUILD_NETWORK:-}" ] && arguments+=(--network "$BUILD_NETWORK")
    DOCKER_BUILDKIT=1 docker build --progress plain "${arguments[@]}" \
        -f "$here/$image.Dockerfile" -t "uprising-$image:$run" "$context"
}
step "the service's image builds" build service "$online" || stop_here
step "the relay's image builds" build relay "$online" || stop_here
step "the image with the checks builds" build checks "$repository" || stop_here

images_are_clean() {
    local image value inspected
    for image in service relay; do
        inspected=$(docker image inspect "uprising-$image:$run" &&
            docker history --no-trunc "uprising-$image:$run") || return 1
        [ "$(docker image inspect -f '{{.Config.User}}' "uprising-$image:$run")" = 10001:10001 ] ||
            { echo "$image runs as root"; return 1; }
        if docker image inspect -f '{{.Config.Env}}' "uprising-$image:$run" | grep -qi proxy; then
            echo "$image has proxy settings"
            return 1
        fi
        for value in "${HTTPS_PROXY:-}" "${HTTP_PROXY:-}" "${https_proxy:-}" "${http_proxy:-}"; do
            if [ -n "$value" ] && grep -qF -- "$value" <<<"$inspected"; then
                echo "$image has the proxy in it"
                return 1
            fi
        done
        docker run --rm --network none --entrypoint sh "uprising-$image:$run" -c '
            [ -z "$(ls -A /relay-key)" ] && [ ! -e /config ] && [ ! -e /build ] &&
            [ ! -e /tmp/roots.pem ]' ||
            { echo "$image has more in it than the program"; return 1; }
    done
}
step "the images run as nobody and hold no proxy, root, key or config" images_are_clean

# --- throwaway certificates, secrets and config

password() { od -An -N16 -tx1 /dev/urandom | tr -d ' \n'; }
password_a=$(password)
password_b=$(password)

configure() {
    local files=$UPRISING_FILES example="$here/files" place
    mkdir -p "$files/service" "$files/relay" "$files/relay-only" "$work/tls" || return 1
    docker run --rm --network none --user "$(id -u):$(id -g)" -v "$work/tls:/tls" \
        "uprising-checks:$run" certificates /tls rooms.example relay.example || return 1
    for place in service relay; do
        cp "$work/tls/certificate.pem" "$files/$place/fullchain.pem" || return 1
        cp "$work/tls/key.pem" "$files/$place/privkey.pem" || return 1
    done
    cp "$work/tls/root.pem" "$files/relay/root.pem" || return 1
    # the example as it is, with made-up sign-ins in the place of the real ones
    {
        sed '/^# Sign-ins/,$d' "$example/service/service.example.toml"
        sed -n '/^\[\[matchmaking.vanilla\]\]/,/^$/p' "$online/config/service-local.toml"
        sed -n '/^\[steam\]/,$p' "$online/config/service-local.toml"
    } >"$files/service/service.toml" || return 1
    cp "$online"/config/synthetic-*.txt "$files/service/" || return 1
    sed 's/^# ca_file/ca_file/' "$example/relay/relay.example.toml" >"$files/relay/relay.toml" || return 1
    sed "s/change-me-a/$password_a/; s/change-me-b/$password_b/" \
        "$example/relay-only/relay.example.toml" >"$files/relay-only/relay.toml" || return 1
    # the programs run as somebody else; $work itself lets nobody in
    chmod -R a+rX "$files"
}
step "certificates, secrets and config are made" configure || stop_here

# --- the whole of it

start_all() { compose up -d --no-build --wait --wait-timeout 120 service relay providers; }
step "service and relay start and are healthy" start_all || stop_here

metric() { service --metrics | awk -v name="$1" '$1 == name { print $2 }'; }

closed_outside() {
    local at
    service --health && compose exec -T relay uprising-relay --config /config/relay.toml --health ||
        return 1
    for at in service/24920 relay/24921; do
        if compose run --rm -T --no-deps --entrypoint bash checks \
            -c "exec 3<>/dev/tcp/$at" 2>/dev/null; then
            echo "$at answers others"
            return 1
        fi
    done
}
step "health and metrics answer inside, and nobody outside" closed_outside

came_from_discord() { checks walkthrough && grep -q "party secret, as from Discord" "$log"; }
step "the walkthrough: private and public sessions, one join from Discord" came_from_discord
step "six players in each of two rooms, nothing lost or mixed up" checks --rooms 2 --seconds 10 players

# while <check> plays, does the rest to the containers. The check says "ready".
during() {
    local name="$project-$1" waited=0
    compose run -d -T --no-deps --name "$name" checks "$1" || return 1
    until docker logs "$name" 2>&1 | grep -qx ready; do
        sleep 1
        waited=$((waited + 1))
        if [ $waited -gt 60 ]; then
            docker logs "$name"
            docker rm -f "$name"
            return 1
        fi
    done
    shift
    "$@"
    local code
    code=$(timeout 150 docker wait "$name")
    docker logs "$name"
    docker rm -f "$name" >/dev/null
    [ "$code" = 0 ]
}
stop_and_start() { compose stop "$1" && sleep 3 && compose start "$1"; }

# the made-up sign-ins are in the service's network, which ends with its container
providers_again() { compose up -d --no-build --no-deps --force-recreate --wait providers; }

step "the service restarts, and a room plays on" during outage-service stop_and_start service
step "the made-up sign-ins are back" providers_again
step "the relay restarts, and everybody gets their seat back" during outage-relay stop_and_start relay

accounts=
back_up() {
    accounts=$(metric uprising_service_accounts)
    [ "${accounts:-0}" -gt 0 ] && service --backup /data/backups/verify.sqlite
}
step "a backup is made while it runs" back_up

restore() { compose run --rm -T --no-deps service --restore /data/backups/verify.sqlite; }
refused_running() {
    local said
    said=$(restore 2>&1) && return 1
    echo "$said"
    grep -q 'a service is running' <<<"$said"
}
step "a restore under a running service is refused" refused_running

lose_and_restore() {
    compose stop service &&
        compose run --rm -T --no-deps --entrypoint sh service -c 'rm /data/service.sqlite*' &&
        restore && compose up -d --no-build --no-deps --wait service && providers_again || return 1
    local now
    now=$(metric uprising_service_accounts)
    echo "$accounts accounts before, $now after"
    [ "$now" = "$accounts" ] && [ "$(metric uprising_service_sessions)" = 0 ]
}
step "the database is lost and comes back from the backup" lose_and_restore

new_key() { service --rotate-relay-key --keep-old-minutes 0 && sleep 2; }
step "the relay gets a new key while both run" new_key
step "everything still works after that" checks walkthrough

stops_well() {
    compose stop service relay || return 1
    local name code
    for name in service relay; do
        code=$(docker inspect -f '{{.State.ExitCode}}' "$(compose ps -aq "$name")")
        echo "$name ended with $code"
        [ "$code" = 0 ] || return 1
    done
}
step "both stop when asked to" stops_well

# --- the relay by itself, with the service gone

relay_alone() {
    compose_alone up -d --no-build --wait --wait-timeout 60 &&
        docker run --rm --network "${alone}_default" "uprising-checks:$run" --seconds 5 \
            fixed relay:24901 "$password_a" relay:24902 "$password_b"
}
step "a relay alone takes six players in each fixed room, with no service" relay_alone

[ "$failed" -eq 0 ]
