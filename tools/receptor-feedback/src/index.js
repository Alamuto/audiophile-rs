// Receptor dos relatos do Audiophile: recebe o JSON do app e abre uma issue num repositório PRIVADO do GitHub,
// com o registro como arquivo. A chave do GitHub fica só aqui (segredo do Cloudflare), nunca no app.
//
//   POST /v1/relatos            { ...relato }            -> 201 { numero }
//   GET  /v1/relatos/:numero    cabeçalho x-relato: id   -> 200 { estado, versao }
//
// Nada do pedido vai para os logs. O endereço IP só serve de chave dos limites. No do dia, o que se guarda (por
// dois dias) é um resumo dele com a chave do GitHub no meio: sem ela, não dá para voltar dele ao endereço.

/** O app manda até 400 KiB de registro (`REGISTRO_MAX`); o corpo tem folga para os outros campos e os escapes. */
const REGISTRO = 400 * 1024;
const TAMANHO = 1024 * 1024;
const POR_INSTALACAO = 10;
/** O código da instalação é o cliente que escolhe; o endereço, não. O dobro, para uma casa com mais de um aparelho. */
const POR_ENDERECO = 20;
/** O que os registros de um dia podem pesar no repositório. Passou disso, o relato entra sem o registro. */
const REGISTROS_POR_DIA = 20 * 1024 * 1024;
const DIA = 24 * 3600;

const TIPOS = { problema: "bug", queda: "queda", ideia: "ideia", opiniao: "opinião" };
const GRAVIDADES = ["impede", "incomoda", "detalhe"];

const resposta = (status, corpo) =>
  new Response(JSON.stringify(corpo), {
    status,
    headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store" },
  });

const texto = (v, max) => typeof v === "string" && v.length <= max;
const inteiro = (v, de, ate) => Number.isInteger(v) && v >= de && v <= ate;
const campos = (v, quantos, max) =>
  Array.isArray(v) && v.length <= quantos && v.every((c) => c && texto(c.nome, 100) && texto(c.texto, max));

/** O que está errado no relato, ou null. */
export function validar(r) {
  if (!r || typeof r !== "object" || Array.isArray(r)) return "corpo";
  if (r.formato !== 1) return "formato";
  if (!texto(r.id, 32) || !/^[0-9a-f]{32}$/.test(r.id)) return "id";
  if (!texto(r.instalacao, 16) || !/^[0-9a-f]{16}$/.test(r.instalacao)) return "instalacao";
  if (!Object.hasOwn(TIPOS, r.tipo)) return "tipo";
  if (!texto(r.versao, 20) || !/^[0-9A-Za-z.+-]+$/.test(r.versao)) return "versao";
  if (!texto(r.sistema, 120)) return "sistema";
  if (!texto(r.idioma, 20)) return "idioma";
  if (!inteiro(r.criado, 0, 1e11)) return "criado";
  if (r.gravidade != null && !GRAVIDADES.includes(r.gravidade)) return "gravidade";
  if (r.nota != null && !inteiro(r.nota, 1, 5)) return "nota";
  if (!texto(r.contato, 200)) return "contato";
  if (!campos(r.campos, 10, 8000)) return "campos";
  if (!campos(r.retrato, 40, 8000)) return "retrato";
  if (!texto(r.passos, 8000)) return "passos";
  if (!texto(r.registro, TAMANHO) || new TextEncoder().encode(r.registro).length > REGISTRO) return "registro";
  if (!r.campos.length && !r.registro && r.nota == null) return "vazio";
  return null;
}

/** O texto num bloco de código que ele não consegue fechar: nada do que a pessoa escreve vira menção, link ou HTML. */
export function bloco(t) {
  const maior = Math.max(0, ...(t.match(/`+/g) ?? []).map((x) => x.length));
  const cerca = "`".repeat(Math.max(3, maior + 1));
  return `${cerca}text\n${t}\n${cerca}`;
}

/** Uma linha só, sem nada que o GitHub interprete num título. */
const titulo = (t) =>
  t
    .replace(/[\r\n\t]+/g, " ")
    .replace(/@/g, "@\u200b")
    .replace(/#(?=\d)/g, "#\u200b")
    .trim()
    .slice(0, 80);

export function issue(r, arquivo, semRegistro = false) {
  const primeiro = titulo(r.campos[0]?.texto ?? "");
  const nomes = { problema: "Problema", queda: "O app caiu", ideia: "Ideia", opiniao: "Opinião" };
  const p = [];
  if (r.passos) p.push("### Passos até aqui", bloco(r.passos.split(" › ").join("\n")));
  for (const c of r.campos) p.push("### " + titulo(c.nome), bloco(c.texto));
  if (r.nota != null) p.push(`### Nota\n${r.nota} de 5`);
  if (r.contato) p.push("### Contato (quer resposta)", bloco(r.contato));
  const ret = [
    ["versão", r.versao],
    ["sistema", r.sistema],
    ["idioma", r.idioma],
    ["instalação", r.instalacao],
    ["criado", new Date(r.criado * 1000).toISOString()],
    ...r.retrato.map((c) => [c.nome, c.texto]),
  ];
  p.push("### Retrato", bloco(ret.map(([a, b]) => `${a}: ${b}`).join("\n")));
  if (arquivo) p.push(`### Registro\n[${arquivo}](../blob/HEAD/${arquivo})`);
  if (semRegistro) p.push("### Registro\nFicou de fora: os registros de hoje já chegaram ao limite.");
  p.push(`<!-- relato:${r.id} -->`);
  const labels = [TIPOS[r.tipo], `v${r.versao}`, r.sistema.split(" ")[0].slice(0, 40) || "?"];
  if (r.gravidade) labels.push(r.gravidade);
  return { title: `${nomes[r.tipo]}${primeiro ? ": " + primeiro : ""}`, body: p.join("\n\n"), labels };
}

function base64(t) {
  const b = new TextEncoder().encode(t);
  let s = "";
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}

async function github(env, metodo, caminho, corpo) {
  return fetch(`https://api.github.com/repos/${env.REPOSITORIO}${caminho}`, {
    method: metodo,
    headers: {
      authorization: `Bearer ${env.GITHUB_TOKEN}`,
      accept: "application/vnd.github+json",
      "x-github-api-version": "2022-11-28",
      "user-agent": "receptor-feedback",
    },
    body: corpo ? JSON.stringify(corpo) : undefined,
  });
}

/** Lê o corpo parando no limite, diga o que disser o content-length. */
async function ler(pedido) {
  const partes = [];
  let n = 0;
  if (!pedido.body) return "";
  for await (const p of pedido.body) {
    n += p.byteLength;
    if (n > TAMANHO) return null;
    partes.push(p);
  }
  return new Blob(partes).text();
}

/** A rede de quem manda: em IPv6, uma casa inteira tem um /64 e troca de endereço à vontade dentro dele. */
export function rede(ip) {
  if (!ip.includes(":") || ip.includes(".")) return ip;
  const [a, b = ""] = ip.toLowerCase().split("::");
  const inicio = a ? a.split(":") : [];
  const fim = b ? b.split(":") : [];
  const zeros = ip.includes("::") ? Array(Math.max(0, 8 - inicio.length - fim.length)).fill("0") : [];
  return [...inicio, ...zeros, ...fim].slice(0, 4).map((x) => x.replace(/^0+(?=.)/, "")).join(":");
}

async function resumo(env, hoje, ip) {
  const bytes = (t) => new TextEncoder().encode(t);
  const k = await crypto.subtle.importKey("raw", bytes(env.GITHUB_TOKEN), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
  const h = await crypto.subtle.sign("HMAC", k, bytes(`${hoje} ${rede(ip)}`));
  return [...new Uint8Array(h).subarray(0, 12)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

async function receber(pedido, env) {
  const t = await ler(pedido);
  if (t === null) return resposta(413, { erro: "grande demais" });
  let r;
  try {
    r = JSON.parse(t);
  } catch {
    return resposta(400, { erro: "json" });
  }
  const erro = validar(r);
  if (erro) return resposta(422, { erro });

  // o mesmo relato de novo (o app não viu a resposta): a mesma issue
  const ja = await env.RELATOS.get(`r:${r.id}`);
  if (ja) return resposta(200, { numero: Number(ja) });

  const hoje = new Date().toISOString().slice(0, 10);
  const daqui = `d:${hoje}:${r.instalacao}`;
  const todos = `d:${hoje}`;
  const dali = `i:${hoje}:${await resumo(env, hoje, pedido.headers.get("cf-connecting-ip") ?? "?")}`;
  const [a, b, c] = await Promise.all([daqui, dali, todos].map((k) => env.RELATOS.get(k)));
  const [meus, doEndereco] = [Number(a), Number(b)];
  // "relatos bytes", numa chave só: cada relato já custa quatro das mil gravações diárias do plano gratuito
  const [total, peso = 0] = (c ?? "0").split(" ").map(Number);
  if (meus >= POR_INSTALACAO || doEndereco >= POR_ENDERECO || total >= Number(env.POR_DIA ?? 200))
    return resposta(429, { erro: "limite do dia" });

  let arquivo = "";
  let pesou = 0;
  const tamanho = new TextEncoder().encode(r.registro).length;
  if (tamanho && peso + tamanho <= REGISTROS_POR_DIA) {
    pesou = tamanho;
    arquivo = `registros/${hoje.slice(0, 7)}/${r.id}.txt`;
    const g = await github(env, "PUT", `/contents/${arquivo}`, {
      message: `registro ${r.id.slice(0, 8)}`,
      content: base64(r.registro),
    });
    // 422: já estava lá, de uma tentativa que parou no meio
    if (!g.ok && g.status !== 422) return falhou(g);
  }
  const g = await github(env, "POST", "/issues", issue(r, arquivo, tamanho > 0 && !pesou));
  if (!g.ok) return falhou(g);
  const numero = (await g.json()).number;
  await Promise.all([
    env.RELATOS.put(`r:${r.id}`, String(numero), { expirationTtl: 400 * DIA }),
    env.RELATOS.put(daqui, String(meus + 1), { expirationTtl: 2 * DIA }),
    env.RELATOS.put(dali, String(doEndereco + 1), { expirationTtl: 2 * DIA }),
    env.RELATOS.put(todos, `${total + 1} ${peso + pesou}`, { expirationTtl: 2 * DIA }),
  ]);
  return resposta(201, { numero });
}

function falhou(g) {
  // só o código: o corpo do GitHub pode repetir o relato
  console.error("github respondeu", g.status);
  return resposta(503, { erro: "fora do ar" });
}

async function andamento(numero, id, env) {
  // só quem tem o código do relato pergunta por ele
  if (!/^[0-9a-f]{32}$/.test(id ?? "") || (await env.RELATOS.get(`r:${id}`)) !== numero)
    return resposta(404, { erro: "não achei" });
  const g = await github(env, "GET", `/issues/${numero}`);
  if (!g.ok) return falhou(g);
  const i = await g.json();
  const nomes = (i.labels ?? []).map((l) => (typeof l === "string" ? l : l.name));
  const estado = i.state === "closed" ? "resolvido" : nomes.includes("andamento") ? "andamento" : "recebido";
  // a versão em que foi resolvido: a etiqueta "resolvido:1.0.11"
  const versao = nomes.find((n) => n.startsWith("resolvido:"))?.slice(10).trim() ?? "";
  return resposta(200, { estado, versao });
}

export default {
  async fetch(pedido, env) {
    try {
      const url = new URL(pedido.url);
      if (env.POR_MINUTO) {
        const { success } = await env.POR_MINUTO.limit({ key: pedido.headers.get("cf-connecting-ip") ?? "?" });
        if (!success) return resposta(429, { erro: "devagar" });
      }
      if (pedido.method === "POST" && url.pathname === "/v1/relatos") return await receber(pedido, env);
      const m = url.pathname.match(/^\/v1\/relatos\/(\d{1,9})$/);
      if (pedido.method === "GET" && m) return await andamento(m[1], pedido.headers.get("x-relato"), env);
      return resposta(404, { erro: "não existe" });
    } catch (e) {
      console.error("falha", e?.name);
      return resposta(500, { erro: "falha" });
    }
  },
};
