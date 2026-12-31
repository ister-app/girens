// A stand-in for a Jellyfin server with more in it than a real one to test
// with has: thousands of films, tracks and items of a playlist. It answers
// what a list needs and tells at /asked which parts of lists were asked for.
//
//   node web/tests/long-jellyfin.mjs [port] [milliseconds an answer takes]

import { createServer } from "node:http";
import { deflateSync, crc32 } from "node:zlib";

const MOVIES = 5003;
const ALBUMS = 1200;
const TRACKS = 20011;
const LISTED = 1234;

const id = (kind, index) => `${kind}${String(index).padStart(31, "0")}`;
const data = { PlaybackPositionTicks: 0, PlayCount: 0, IsFavorite: false, Played: false };
const items = {
    Movie: (index) => ({ Id: id("a", index), Name: `Film ${index + 1}`, Type: "Movie", MediaType: "Video", ProductionYear: 1950 + (index % 75), RunTimeTicks: 60e9, ImageTags: { Primary: "p" }, UserData: data }),
    MusicAlbum: (index) => ({ Id: id("b", index), Name: `Album ${index + 1}`, Type: "MusicAlbum", AlbumArtist: "Somebody", ImageTags: { Primary: "p" }, UserData: data }),
    Audio: (index) => ({ Id: id("c", index), Name: `Track ${index + 1}`, Type: "Audio", MediaType: "Audio", Album: "An album", AlbumId: id("b", 0), AlbumArtist: "Somebody", ArtistItems: [{ Name: "Somebody", Id: id("d", 0) }], IndexNumber: (index % 12) + 1, RunTimeTicks: 18e8, ImageTags: { Primary: "p" }, UserData: data }),
    MusicArtist: (index) => ({ Id: id("d", index), Name: `Artist ${index + 1}`, Type: "MusicArtist", ImageTags: { Primary: "p" }, UserData: data }),
    Playlist: (index) => ({ Id: id("e", index), Name: "A long playlist", Type: "Playlist", MediaType: "Audio", ChildCount: LISTED, RecursiveItemCount: LISTED, RunTimeTicks: 18e8 * LISTED, ImageTags: {}, UserData: data }),
};
const kinds = { a: "Movie", b: "MusicAlbum", c: "Audio", d: "MusicArtist", e: "Playlist" };
const counts = { Movie: MOVIES, MusicAlbum: ALBUMS, Audio: TRACKS, MusicArtist: 700, Playlist: 1 };

/** A picture of one colour, another for every item. */
function png(seed) {
    const chunk = (type, body) => {
        const named = Buffer.concat([Buffer.from(type), body]);
        const length = Buffer.alloc(4);
        length.writeUInt32BE(body.length);
        const sum = Buffer.alloc(4);
        sum.writeUInt32BE(crc32(named));
        return Buffer.concat([length, named, sum]);
    };
    const [width, height] = [20, 30];
    const head = Buffer.alloc(13);
    head.writeUInt32BE(width, 0);
    head.writeUInt32BE(height, 4);
    head.set([8, 2, 0, 0, 0], 8);
    const line = Buffer.concat([
        Buffer.from([0]),
        Buffer.concat(Array(width).fill(Buffer.from([(seed * 53) % 200, (seed * 97) % 200, (seed * 31) % 200]))),
    ]);
    return Buffer.concat([
        Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
        chunk("IHDR", head),
        chunk("IDAT", deflateSync(Buffer.concat(Array(height).fill(line)))),
        chunk("IEND", Buffer.alloc(0)),
    ]);
}

/** Starts the server; `asked` holds each part of a list that was asked for. */
export function serve(port = 8097, delay = 0) {
    const asked = [];
    const server = createServer((request, response) => {
        const url = new URL(request.url, "http://localhost");
        const query = (name) => url.searchParams.get(name) ?? url.searchParams.get(name[0].toUpperCase() + name.slice(1));
        const headers = {
            "Access-Control-Allow-Origin": "*",
            "Access-Control-Allow-Headers": "*, Authorization, Content-Type",
            "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
        };
        const answer = (body, after = 0) =>
            setTimeout(() => {
                response.writeHead(200, { ...headers, "Content-Type": "application/json" });
                response.end(JSON.stringify(body));
            }, after);
        const list = (kind, total) => {
            const start = Number(query("startIndex") ?? 0);
            const size = Number(query("limit") ?? total);
            // The rows of the home page have another order or a filter.
            if (query("startIndex") !== null) asked.push({ list: kind, start, size });
            const found = [];
            for (let index = start; index < Math.min(start + size, total); index++) {
                found.push(items[kind](index));
            }
            answer({ Items: found, TotalRecordCount: total, StartIndex: start }, delay);
        };
        const nothing = () => answer({ Items: [], TotalRecordCount: 0, StartIndex: 0 });
        const path = url.pathname;
        if (request.method === "OPTIONS") {
            response.writeHead(204, headers);
            return response.end();
        }
        if (path === "/asked") return answer(asked);
        if (path === "/System/Info/Public")
            return answer({ Id: "f".repeat(32), ServerName: "A long library", Version: "10.11.0", ProductName: "Jellyfin Server" });
        if (path === "/Users/AuthenticateByName")
            return answer({ AccessToken: "token", ServerId: "f".repeat(32), User: { Id: "1".repeat(32), Name: "tester" } });
        if (path === "/Users/Me") return answer({ Id: "1".repeat(32), Name: "tester", Policy: {} });
        if (path === "/QuickConnect/Enabled") return answer(false);
        if (path === "/UserViews")
            return answer({
                Items: [
                    { Id: "2".repeat(32), Name: "Movies", Type: "CollectionFolder", CollectionType: "movies" },
                    { Id: "3".repeat(32), Name: "Music", Type: "CollectionFolder", CollectionType: "music" },
                ],
                TotalRecordCount: 2,
            });
        if (path === "/Items/Latest") return answer([]);
        const picture = /^\/Items\/(\w+)\/Images\//.exec(path);
        if (picture) {
            response.writeHead(200, { ...headers, "Content-Type": "image/png" });
            return response.end(png(Number(picture[1].slice(-6)) || 0));
        }
        if (/^\/Playlists\/\w+\/Items$/.test(path)) {
            const start = Number(query("startIndex") ?? 0);
            const size = Number(query("limit") ?? LISTED);
            asked.push({ list: "PlaylistItems", start, size });
            const found = [];
            for (let index = start; index < Math.min(start + size, LISTED); index++) {
                found.push({ ...items.Audio(index), PlaylistItemId: id("9", index) });
            }
            return answer({ Items: found, TotalRecordCount: LISTED, StartIndex: start }, delay);
        }
        if (path === "/Artists/AlbumArtists") return list("MusicArtist", counts.MusicArtist);
        if (path === "/Items") {
            const kind = query("includeItemTypes");
            if (query("filters") || !counts[kind]) return nothing();
            return list(kind, counts[kind]);
        }
        const one = /^\/Items\/(\w+)$/.exec(path);
        if (one && kinds[one[1][0]]) return answer(items[kinds[one[1][0]]](Number(one[1].slice(1))));
        if (path.startsWith("/UserItems") || path.startsWith("/Shows")) return nothing();
        response.writeHead(404, headers);
        response.end();
    });
    return new Promise((ready) => server.listen(port, () => ready({ asked, close: () => server.close() })));
}

if (process.argv[1] && import.meta.url === `file://${process.argv[1]}`) {
    const port = Number(process.argv[2] ?? 8097);
    await serve(port, Number(process.argv[3] ?? 0));
    console.log(`listening on ${port}`);
}
