// node --test teste.mjs        testa o receptor com um GitHub de mentira
// node teste.mjs servir 8787   sobe o receptor aqui, com o GitHub de mentira (para testar o app sem internet)
import assert from "node:assert/strict";
import http from "node:http";
import { test as rodar } from "node:test";
import receptor, { bloco, issue, rede, validar } from "./src/index.js";

// servindo, os testes não rodam: eles trocariam o GitHub de mentira debaixo do servidor
const test = process.argv[2] === "servir" ? () => {} : rodar;

function ambiente() {
  const kv = new Map();
  const feito = { issues: [], arquivos: {}, status: 0 };
  globalThis.fetch = async (url, o) => {
    assert.ok(url.startsWith("https://api.github.com/repos/dono/caixa/"));
    assert.equal(o.headers.authorization, "Bearer chave-de-teste");
    if (feito.status) return new Response("{}", { status: feito.status });
    const c = url.split("/repos/dono/caixa")[1];
    const b = o.body && JSON.parse(o.body);
    if (o.method === "PUT") {
      feito.arquivos[c] = Buffer.from(b.content, "base64").toString();
      return Response.json({}, { status: 201 });
    }
    if (o.method === "POST") {
      feito.issues.push({ ...b, state: "open" });
      return Response.json({ number: feito.issues.length }, { status: 201 });
    }
    return Response.json(feito.issues[Number(c.split("/").pop()) - 1]);
  };
  const env = {
    REPOSITORIO: "dono/caixa",
    GITHUB_TOKEN: "chave-de-teste",
    RELATOS: { get: async (k) => kv.get(k) ?? null, put: async (k, v) => void kv.set(k, v) },
  };
  return { env, feito, kv };
}

let n = 0;
const relato = (mais = {}) => ({
  formato: 1,
  id: (++n).toString(16).padStart(32, "0"),
  tipo: "problema",
  instalacao: "0123456789abcdef",
  versao: "1.0.10",
  sistema: "Windows 11 (26300) x86_64",
  idioma: "pt-BR",
  criado: 1766000000,
  gravidade: "impede",
  nota: null,
  contato: "",
  campos: [{ nome: "O que aconteceu", texto: "Parou @alguem #12 ```\n<img src=x>" }],
  retrato: [{ nome: "faixas", texto: "10" }],
  passos: "10:00:00 abriu Soulseek › 10:00:01 Slsk Entrar",
  registro: "linha é\n",
  ...mais,
});
const mandar = (env, r, cru, ip) =>
  receptor.fetch(
    new Request("https://x/v1/relatos", {
      method: "POST",
      body: cru ?? JSON.stringify(r),
      headers: ip ? { "cf-connecting-ip": ip } : {},
    }),
    env,
  );

test("um relato vira issue com o registro, uma vez só", async () => {
  const { env, feito } = ambiente();
  const r = relato();
  const a = await mandar(env, r);
  assert.equal(a.status, 201);
  assert.deepEqual(await a.json(), { numero: 1 });
  const b = await mandar(env, r);
  assert.deepEqual([b.status, await b.json()], [200, { numero: 1 }]);
  assert.equal(feito.issues.length, 1);
  assert.deepEqual(Object.values(feito.arquivos), ["linha é\n"]);
  const i = feito.issues[0];
  assert.deepEqual(i.labels, ["bug", "v1.0.10", "Windows", "impede"]);
  assert.ok(i.body.includes("10:00:00 abriu Soulseek\n10:00:01 Slsk Entrar"));
  assert.ok(!/@alguem/.test(i.title), "o título não menciona ninguém");
});

test("o texto da pessoa não escapa do bloco", () => {
  const t = "a\n````\n@alguem";
  assert.ok(bloco(t).startsWith("`````text\n") && bloco(t).endsWith("\n`````"));
  assert.ok(issue(relato(), "").body.includes("````text\nParou"));
});

test("recusa o que não é um relato", async () => {
  const { env, feito } = ambiente();
  assert.equal((await mandar(env, null, "{")).status, 400);
  assert.equal((await mandar(env, null, "x".repeat(1024 * 1024 + 1))).status, 413);
  for (const m of [
    { id: "x" },
    { tipo: "__proto__" },
    { nota: 9 },
    { versao: "1 @x" },
    { campos: "x" },
    { campos: [], registro: "" },
    { gravidade: "sim" },
    { contato: null },
    { registro: "x".repeat(400 * 1024 + 1) },
    { registro: "é".repeat(200 * 1024 + 1) },
  ])
    assert.equal((await mandar(env, relato(m))).status, 422, JSON.stringify(m));
  assert.equal(validar(null), "corpo");
  assert.equal(feito.issues.length, 0);
  assert.equal((await receptor.fetch(new Request("https://x/"), env)).status, 404);
});

test("limites por instalação e por dia", async () => {
  const { env } = ambiente();
  for (let i = 0; i < 10; i++) assert.equal((await mandar(env, relato())).status, 201);
  assert.equal((await mandar(env, relato())).status, 429);
  env.POR_DIA = "11";
  assert.equal((await mandar(env, relato({ instalacao: "f".repeat(16) }))).status, 201);
  assert.equal((await mandar(env, relato({ instalacao: "e".repeat(16) }))).status, 429);
  env.POR_MINUTO = { limit: async () => ({ success: false }) };
  assert.equal((await mandar(env, relato())).status, 429);
});

test("trocar o código da instalação não foge do limite", async () => {
  const { env, kv } = ambiente();
  const outra = () => relato({ instalacao: (++n).toString(16).padStart(16, "0") });
  for (let i = 0; i < 20; i++) assert.equal((await mandar(env, outra(), undefined, "203.0.113.7")).status, 201);
  assert.equal((await mandar(env, outra(), undefined, "203.0.113.7")).status, 429);
  // os outros continuam entrando
  assert.equal((await mandar(env, outra(), undefined, "203.0.113.8")).status, 201);
  // nem o endereço nem um resumo que se refaça só com ele ficam guardados
  const guardado = JSON.stringify([...kv]);
  assert.ok(!guardado.includes("203.0.113"));
  assert.ok([...kv.keys()].filter((k) => k.startsWith("i:")).every((k) => /^i:\d{4}-\d\d-\d\d:[0-9a-f]{24}$/.test(k)));
});

test("em IPv6 vale a rede, não o endereço", () => {
  assert.equal(rede("2001:db8:1:2:aaaa::1"), "2001:db8:1:2");
  assert.equal(rede("2001:0DB8:0001:0002:1:2:3:4"), "2001:db8:1:2");
  assert.equal(rede("2001:db8::1"), "2001:db8:0:0");
  assert.equal(rede("::1"), "0:0:0:0");
  assert.equal(rede("203.0.113.7"), "203.0.113.7");
  assert.equal(rede("?"), "?");
});

test("passado o peso do dia, o relato entra sem o registro", async () => {
  const { env, feito, kv } = ambiente();
  const hoje = new Date().toISOString().slice(0, 10);
  // o contador como a versão anterior o deixou
  kv.set(`d:${hoje}`, "3");
  const registro = "x".repeat(400 * 1024);
  assert.equal((await mandar(env, relato({ registro }))).status, 201);
  assert.equal(kv.get(`d:${hoje}`), `4 ${400 * 1024}`);
  kv.set(`d:${hoje}`, `5 ${20 * 1024 * 1024 - 10}`);
  assert.equal((await mandar(env, relato({ registro }))).status, 201);
  assert.equal(Object.keys(feito.arquivos).length, 1);
  assert.ok(feito.issues[1].body.includes("Ficou de fora"));
  assert.equal(kv.get(`d:${hoje}`), `6 ${20 * 1024 * 1024 - 10}`);
});

test("GitHub fora do ar: o app tenta depois", async () => {
  const { env, feito } = ambiente();
  const r = relato();
  feito.status = 500;
  assert.equal((await mandar(env, r)).status, 503);
  feito.status = 0;
  assert.equal((await mandar(env, r)).status, 201);
});

test("andamento só para quem mandou", async () => {
  const { env, feito } = ambiente();
  const r = relato();
  await mandar(env, r);
  const ver = async (id) => {
    const x = await receptor.fetch(new Request("https://x/v1/relatos/1", { headers: id ? { "x-relato": id } : {} }), env);
    return [x.status, await x.json()];
  };
  assert.deepEqual(await ver(r.id), [200, { estado: "recebido", versao: "" }]);
  assert.equal((await ver("f".repeat(32)))[0], 404);
  assert.equal((await ver())[0], 404);
  feito.issues[0].labels = [{ name: "andamento" }];
  assert.equal((await ver(r.id))[1].estado, "andamento");
  feito.issues[0].state = "closed";
  feito.issues[0].labels = [{ name: "resolvido:1.0.11" }];
  assert.deepEqual((await ver(r.id))[1], { estado: "resolvido", versao: "1.0.11" });
});

if (process.argv[2] === "servir") {
  const { env, feito } = ambiente();
  http
    .createServer(async (q, s) => {
      const partes = [];
      for await (const p of q) partes.push(p);
      const antes = feito.issues.length;
      const r = await receptor.fetch(
        new Request(`http://127.0.0.1${q.url}`, {
          method: q.method,
          headers: q.headers,
          body: q.method === "POST" ? Buffer.concat(partes) : undefined,
        }),
        env,
      );
      s.writeHead(r.status, Object.fromEntries(r.headers));
      s.end(await r.text());
      console.log(q.method, q.url, r.status);
      for (const i of feito.issues.slice(antes)) console.log(`${i.title}\n[${i.labels}]\n${i.body}\n`);
    })
    .listen(Number(process.argv[3] ?? 8787), "127.0.0.1", () => console.log("no ar"));
}
