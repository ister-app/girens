// What the browser of a television of some years ago does not know yet,
// and the page or what it is built with asks for: added where it lacks.
// Each is the plain part of the real one, enough for how it is used here.

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any

function add(to: Any, name: string, value: unknown): void {
    if (to && !(name in to)) Object.defineProperty(to, name, { value, configurable: true, writable: true });
}

// Chromium 93.
add(Object, "hasOwn", (object: object, key: PropertyKey) => Object.prototype.hasOwnProperty.call(object, key));

// Chromium 92.
function at(this: ArrayLike<unknown>, index: number): unknown {
    const whole = Math.trunc(index) || 0;
    return this[whole < 0 ? this.length + whole : whole];
}
for (const kind of [Array, String, Int8Array, Uint8Array, Uint8ClampedArray, Int16Array, Uint16Array, Int32Array, Uint32Array, Float32Array, Float64Array]) {
    add(kind.prototype, "at", at);
}

// Chromium 97.
add(Array.prototype, "findLast", function <T>(this: T[], test: (value: T, index: number, all: T[]) => unknown): T | undefined {
    for (let index = this.length - 1; index >= 0; index--) if (test(this[index], index, this)) return this[index];
    return undefined;
});
add(Array.prototype, "findLastIndex", function <T>(this: T[], test: (value: T, index: number, all: T[]) => unknown): number {
    for (let index = this.length - 1; index >= 0; index--) if (test(this[index], index, this)) return index;
    return -1;
});

// Chromium 103.
add(AbortSignal, "timeout", (after: number) => {
    const control = new AbortController();
    setTimeout(() => control.abort(), after);
    return control.signal;
});

// Chromium 92.
add(globalThis.crypto, "randomUUID", () => {
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const text = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${text.slice(0, 8)}-${text.slice(8, 12)}-${text.slice(12, 16)}-${text.slice(16, 20)}-${text.slice(20)}`;
});

// Chromium 98. Without what cannot be written as text, which is not handed over here.
add(globalThis, "structuredClone", (value: unknown) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value))));

export {};
