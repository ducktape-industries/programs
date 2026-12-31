// email's carrier on Cloudflare: each mail to the domain is sealed here and said at the network's
// door, each letter an app asked for is written here in its approved words, and each letter the network
// tells of is taken there and sent. Nothing is kept here. What is sealed, signed and read is the Rust
// beside this (`src/`), as `carrier.wasm`.
import carrier from "./carrier.wasm";

const RANDOM = 96;
const ASKED = "/asked/";

// A module of its own for each question, whose memory goes with it: a Worker has 128 MB, and a mail
// may take 25 MB, so one is read straight into that memory and never held here beside it.
async function ask(env, does, given = {}, size = 0, chunks = []) {
  const { memory, room, ask } = new WebAssembly.Instance(carrier, {}).exports;
  const { SEED: seed, NETWORK: network, PROGRAM: program } = env;
  const asked = new TextEncoder().encode(JSON.stringify({ seed, network, program, does, ...given }));
  const words = room(asked.length);
  const bytes = room(size);
  new Uint8Array(memory.buffer, words, asked.length).set(asked);
  const into = new Uint8Array(memory.buffer, bytes, size);
  let filled = 0;
  for await (const chunk of chunks) {
    into.set(chunk, filled);
    filled += chunk.length;
  }
  if (filled !== size) throw new Error(`${filled} bytes came of ${size}`);
  const stands = ask(words, asked.length, bytes, size);
  const [saidAt, saidSize, madeAt, madeSize] = new Uint32Array(memory.buffer, stands, 4);
  const said = JSON.parse(new TextDecoder().decode(new Uint8Array(memory.buffer, saidAt, saidSize)));
  if (said.error) throw new Error(said.error);
  return { ...said, bytes: new Uint8Array(memory.buffer, madeAt, madeSize) };
}

async function* together(...sources) {
  for (const source of sources) yield* source;
}

async function answered(response) {
  if (!response.ok) throw new Error(`the door answered ${response.status}: ${await response.text()}`);
  return new Uint8Array(await response.arrayBuffer());
}

async function say(env, body) {
  return answered(await fetch(`${env.DOOR}/said`, { method: "POST", body }));
}

// The letter the network told of, and the head of what the door handed over for it. What the door
// answered and the memory it was opened in are let go of here: each is as large as the files are.
async function letter(env, took) {
  let handed = await say(env, took.bytes);
  const opened = await ask(env, "letter", {}, handed.length, [handed]);
  handed = handed.slice(0, opened.handed);
  const { message, bytes } = opened;
  let from = 0;
  for (const file of message?.attachments ?? []) {
    file.content = bytes.slice(from, from + file.size);
    from += file.size;
    delete file.size;
  }
  return { message, handed };
}

async function send(env, message) {
  try {
    const { messageId } = await env.EMAIL.send(message);
    return { sent: messageId ?? null };
  } catch (error) {
    const isItsAnswer = error.code && error.code !== "E_INTERNAL_SERVER_ERROR";
    if (!isItsAnswer) throw error;
    return { refused: error.message };
  }
}

// What the door answers of the address a mail came to. One built before `/sealing/` knows no such path,
// and is asked the older one.
async function sealing(env, address) {
  const at = (path) => fetch(`${env.DOOR}/${path}/${encodeURIComponent(address)}`);
  const said = await at("sealing");
  const older = said.status === 404;
  return { older, open: await answered(older ? await at("mailbox") : said) };
}

async function carry(env, took) {
  const { message, handed } = await letter(env, took);
  const how = message ? await send(env, message) : "not_opened";
  const went = await ask(env, "went", { letter: took.letter, how }, handed.length, [handed]);
  await say(env, went.bytes);
}

async function write(env, path) {
  const letter = await answered(await fetch(`${env.DOOR}${path}`));
  const wrote = await ask(env, "wrote", { path }, letter.length, [letter]);
  if (wrote.nothing) return 404;
  await say(env, wrote.bytes);
  return 204;
}

export default {
  // Whatever is thrown here is a temporary error to the server that sends the mail, which keeps it
  // and tries again.
  async email(message, env) {
    const address = message.to;
    const { open, older } = await sealing(env, address);
    const random = crypto.getRandomValues(new Uint8Array(RANDOM));
    const size = random.length + open.length + Number(message.rawSize);
    const chunks = together([random, open], message.raw);
    const came = await ask(env, "came", { address, open: open.length, older }, size, chunks);
    if (came.nobody) return message.setReject("No such address");
    await say(env, came.bytes);
  },

  // Anyone may ask this address about a letter and hang up, which ends whatever is not waited for by
  // `waitUntil`: that gives a letter the door handed over 30 seconds more to go out.
  async fetch(request, env, ctx) {
    const { pathname: path } = new URL(request.url);
    if (path === "/") {
      const { signs, opens } = await ask(env, "keys");
      return Response.json({ signs, opens });
    }
    if (path.startsWith(ASKED)) {
      const written = write(env, path);
      ctx.waitUntil(written);
      return new Response(null, { status: await written });
    }
    const took = await ask(env, "took", { path });
    if (!took.letter) return new Response(null, { status: 404 });
    const carried = carry(env, took);
    ctx.waitUntil(carried);
    await carried;
    return new Response(null, { status: 204 });
  },
};
