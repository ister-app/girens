// Pictures are fetched a few at a time.
//
// A browser asks one server for a hundred pictures at once when a page
// shows that many, where the other applications never ask for more than a
// handful. A Plex server makes every picture to size itself and locks up
// under such a wave, so the page holds back as the others do: each picture
// waits for its turn, and one that left the screen gives its turn up.

/** How many pictures are fetched at once from one host. */
const MAX_AT_ONCE = 4;

interface Waiting {
    go: () => void;
}

interface Host {
    busy: number;
    waiting: Waiting[];
}

const hosts = new Map<string, Host>();

function hostOf(url: string): string {
    try {
        return new URL(url, location.href).host;
    } catch {
        return "";
    }
}

function next(host: Host): void {
    while (host.busy < MAX_AT_ONCE) {
        // The one asked for last is most likely still on screen.
        const one = host.waiting.pop();
        if (!one) return;
        host.busy++;
        one.go();
    }
}

export interface Turn {
    /** Becomes true when it is this picture's turn. */
    readonly started: boolean;
    /** The picture is there, failed, or is not wanted any more. */
    done(): void;
}

/**
 * Waits for a turn to fetch `url`, then calls `start`. `done()` must be
 * called once, whether it came to a turn or not.
 */
export function takeTurn(url: string, start: () => void): Turn {
    const name = hostOf(url);
    let host = hosts.get(name);
    if (!host) hosts.set(name, (host = { busy: 0, waiting: [] }));
    const queue = host;
    let started = false;
    let finished = false;
    const waiting: Waiting = {
        go() {
            started = true;
            start();
        },
    };
    queue.waiting.push(waiting);
    next(queue);
    return {
        get started() {
            return started;
        },
        done() {
            if (finished) return;
            finished = true;
            if (started) queue.busy--;
            else queue.waiting = queue.waiting.filter((one) => one !== waiting);
            next(queue);
        },
    };
}
