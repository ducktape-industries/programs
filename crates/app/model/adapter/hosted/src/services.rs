//! The companies, a row each, by the word each is known by. A row holds what its company's own documents
//! say and what its service answered when it was asked (`tests/recorded`): nothing here is guessed from how
//! another one works.
use chat_completions::wire::converses;
use chat_completions::{At, Reasoning, Server, reasoning_where_needed};
use model_adapter_trait::Seals;
use serde_json::{Value, json};

use crate::says;
use crate::sentences::{azure_terms, kimi_code_terms};
use crate::service::{By, Had, Known, Left, Service, Words};

fn chat(_: &str) -> Words {
    Words::Chat
}

/// A service that speaks chat completions alone.
const fn chats(server: Server, product: &'static str, ways: &'static [Had]) -> Service {
    Service {
        server,
        product,
        ways,
        words: chat,
        seals: Seals::Nobody,
        known: &[],
    }
}

fn always_reasoning_content(_: &str) -> Reasoning {
    Reasoning::Always("reasoning_content")
}

/// OpenAI's own models, which refuse tools beside thinking in chat completions. The ones it gave away are
/// served as any other's are.
fn is_openais(id: &str) -> bool {
    let numbered = |rest: &str| rest.starts_with(|letter: char| letter.is_ascii_digit());
    let sold = id.starts_with("gpt-") && !id.starts_with("gpt-oss");
    sold || id.strip_prefix('o').is_some_and(numbered)
}

fn azure_words(id: &str) -> Words {
    match is_openais(id) {
        true => Words::Responses(""),
        false => Words::Chat,
    }
}

/// A model is listed once for each release, by its name and the day it was made, and is deployed under its
/// name alone.
fn azure_rows(listed: Value) -> Option<Vec<Value>> {
    let mut rows: Vec<Value> = Vec::new();
    for mut row in chat_completions::wire::rows(listed)? {
        let name = undated(row["id"].as_str()?).to_owned();
        if !rows.iter().any(|other| other["id"] == *name) {
            row["id"] = json!(name);
            rows.push(row);
        }
    }
    Some(rows)
}

fn undated(id: &str) -> &str {
    let at = id.len().saturating_sub("-2025-04-14".len());
    let Some((name, day)) = id.split_at_checked(at) else {
        return id;
    };
    let shape = day.bytes().map(|byte| match byte {
        b'0'..=b'9' => b'0',
        byte => byte,
    });
    match shape.eq(*b"-0000-00-00") {
        true => name,
        false => id,
    }
}

fn bedrock_words(id: &str) -> Words {
    match id.split_once('.') {
        Some(("anthropic", _)) => Words::Messages("/anthropic"),
        Some(("openai", model)) if is_openais(model) => Words::Responses("/openai/v1"),
        _ => Words::Chat,
    }
}

/// Its list has a shape of its own: the rows in `result`, the name in `name`, and the window among
/// `properties`.
fn cloudflare_rows(mut listed: Value) -> Option<Vec<Value>> {
    let Value::Array(rows) = listed["result"].take() else {
        return None;
    };
    let row = |row: Value| {
        let properties = row["properties"].as_array();
        let window = properties.into_iter().flatten().find_map(|property| {
            let is_it = property["property_id"] == "context_window";
            is_it.then(|| property["value"].as_str()?.parse::<u64>().ok())?
        });
        json!({ "id": row["name"], "context_window": window })
    };
    Some(rows.into_iter().map(row).collect())
}

/// Mistral takes a call's id of nine letters and digits alone, so any other stands for one, the same each
/// time it is sent.
fn nine_letters(id: &str) -> String {
    let is_taken = id.len() == 9 && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if is_taken {
        return id.to_owned();
    }
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{:09x}", hash >> 28)
}

const ANTHROPIC: Words = Words::Messages("/anthropic");
const OPENAI: Words = Words::Responses("/openai/v1");
const GOOGLE: Words = Words::Gemini("/google/v1beta");

/// OpenCode takes each model in the words of whoever made it, and those of other makers in Anthropic's where
/// it says so in its list: `messages` has them.
fn opencode_words(id: &str, messages: &[&str]) -> Words {
    let of = |makers: &[&str]| makers.iter().any(|maker| id.starts_with(maker));
    let in_anthropics = of(&["claude-"]) || messages.contains(&id);
    if in_anthropics {
        return ANTHROPIC;
    }
    if of(&["gpt-", "grok-", "muse-", "subq-"]) {
        return OPENAI;
    }
    match of(&["gemini-"]) {
        true => GOOGLE,
        false => Words::Chat,
    }
}

fn zen_words(id: &str) -> Words {
    let messages = ["qwen3.5-plus", "qwen3.6-plus", "qwen3.8-flash"];
    opencode_words(id, &messages)
}

fn go_words(id: &str) -> Words {
    let messages = [
        "minimax-m3",
        "qwen3.7-plus",
        "qwen3.8-flash",
        "qwen3.8-max",
        "qwen4-max",
    ];
    opencode_words(id, &messages)
}

/// Whether OpenCode takes a model in the words it would be asked in, as its row says. One it takes in others
/// is left out of the list, for it would refuse every turn.
fn takes(row: &Value, words: fn(&str) -> Words) -> bool {
    let named = match words(row["id"].as_str().unwrap_or_default()) {
        Words::Chat => "chat-completions",
        Words::Messages(_) => "messages",
        Words::Responses(_) => "responses",
        Words::Gemini(_) => "generate-content",
    };
    row["type"] == "chat" && row["api"].get(named).is_some()
}

fn opencode_reasoning(model: &str) -> Reasoning {
    match reasoning_where_needed(model) {
        Reasoning::Left => Reasoning::Sent("reasoning_content"),
        needed => needed,
    }
}

const fn opencode(
    provider: &'static str,
    name: &'static str,
    lists: &'static str,
    talks: fn(&Value) -> bool,
) -> Server {
    Server {
        turns: "/openai/v1/chat/completions",
        lists: At::Root(lists),
        talks,
        first: &["kimi-k*pro", "kimi-k"],
        session: Some("x-opencode-session"),
        reasoning: opencode_reasoning,
        length: "max_tokens",
        ..Server::hosted(provider, name)
    }
}

fn has(row: &Value, at: &str, word: &str) -> bool {
    let words = row[at].as_array().into_iter().flatten();
    words.into_iter().any(|said| said == word)
}

pub(crate) static SERVICES: [Service; 26] = [
    Service {
        seals: Seals::Account,
        words: bedrock_words,
        ..chats(
            Server {
                turns: "/v1/chat/completions",
                lists: At::Base("/v1/models"),
                first: &["openai.gpt-oss-120b"],
                ..Server::hosted("amazon-bedrock", "Amazon")
            },
            "Amazon Bedrock",
            &[Had {
                by: By::KeyAt(&[Left {
                    name: "region",
                    label: "AWS Region",
                    example: "us-east-1",
                }]),
                ..Had::by_key(
                    "bedrock-key",
                    "Amazon Bedrock",
                    "https://bedrock-mantle.{region}.api.aws",
                )
            }],
        )
    },
    chats(
        Server {
            first: &["Ling-"],
            length: "max_tokens",
            says: says::thinking,
            ..Server::hosted("ant-ling", "Ant Ling")
        },
        "Ant Ling",
        &[Had::by_key(
            "ant-ling-key",
            "Ant Ling",
            "https://api.ant-ling.com/v1",
        )],
    ),
    Service {
        seals: Seals::Account,
        words: azure_words,
        ..chats(
            Server {
                rows: azure_rows,
                talks: |row| row["capabilities"]["chat_completion"] == true && converses(row, &[]),
                first: &["gpt-"],
                ..Server::hosted("azure", "Microsoft")
            },
            "Azure OpenAI",
            &[Had {
                by: By::KeyAt(&[Left {
                    name: "resource",
                    label: "Resource name",
                    example: "contoso-east",
                }]),
                terms: Some(azure_terms),
                ..Had::by_key(
                    "azure-key",
                    "Azure OpenAI",
                    "https://{resource}.openai.azure.com/openai/v1",
                )
            }],
        )
    },
    chats(
        Server {
            first: &["zai-org/GLM-"],
            length: "max_tokens",
            ..Server::hosted("baseten", "Baseten")
        },
        "Baseten",
        &[Had::by_key(
            "baseten-key",
            "Baseten",
            "https://inference.baseten.co/v1",
        )],
    ),
    chats(
        Server {
            first: &["gpt-oss-120b"],
            ..Server::hosted("cerebras", "Cerebras")
        },
        "Cerebras",
        &[Had::by_key(
            "cerebras-key",
            "Cerebras",
            "https://api.cerebras.ai/v1",
        )],
    ),
    chats(
        Server {
            turns: "/v1/chat/completions",
            lists: At::Base("/models/search?task=Text%20Generation&per_page=100"),
            rows: cloudflare_rows,
            first: &["@cf/zai-org/glm-"],
            ..Server::hosted("cloudflare", "Cloudflare")
        },
        "Cloudflare Workers AI",
        &[Had {
            by: By::KeyAt(&[Left {
                name: "account",
                label: "Account ID",
                example: "023e105f4ecef8ad9ca31a8372d0c353",
            }]),
            ..Had::by_key(
                "cloudflare-key",
                "Cloudflare",
                "https://api.cloudflare.com/client/v4/accounts/{account}/ai",
            )
        }],
    ),
    chats(
        Server {
            first: &["deepseek-v*pro", "deepseek-v"],
            reasoning: always_reasoning_content,
            length: "max_tokens",
            says: says::thinking_up_to_max,
            ..Server::hosted("deepseek", "DeepSeek")
        },
        "DeepSeek",
        &[Had::by_key(
            "deepseek-key",
            "DeepSeek",
            "https://api.deepseek.com",
        )],
    ),
    chats(
        Server {
            talks: |row| {
                row["supports_chat"] != false
                    && row["supports_tools"] != false
                    && converses(row, &[])
            },
            first: &["accounts/fireworks/models/kimi-k"],
            session: Some("x-session-affinity"),
            ..Server::hosted("fireworks", "Fireworks AI")
        },
        "Fireworks AI",
        &[Had::by_key(
            "fireworks-key",
            "Fireworks AI",
            "https://api.fireworks.ai/inference/v1",
        )],
    ),
    chats(
        Server {
            talks: |row| converses(row, &["orpheus", "compound"]),
            first: &["openai/gpt-oss-120b"],
            reasoning: |_| Reasoning::Left,
            ..Server::hosted("groq", "Groq")
        },
        "Groq",
        &[Had::by_key(
            "groq-key",
            "Groq",
            "https://api.groq.com/openai/v1",
        )],
    ),
    chats(
        Server {
            talks: |row| {
                let served = row["providers"].as_array().into_iter().flatten();
                let mut served = served.into_iter();
                served.any(|by| by["supports_tools"] == true) && converses(row, &[])
            },
            first: &["moonshotai/Kimi-K*Pro", "moonshotai/Kimi-K"],
            ..Server::hosted("huggingface", "Hugging Face")
        },
        "Hugging Face",
        &[Had::by_key(
            "huggingface-key",
            "Hugging Face",
            "https://router.huggingface.co/v1",
        )],
    ),
    chats(
        Server {
            first: &["kimi-for-coding"],
            headers: &[("user-agent", "Ducktape")],
            reasoning: always_reasoning_content,
            length: "max_tokens",
            ..Server::hosted("kimi-code", "Moonshot AI")
        },
        "Kimi Code",
        &[
            Had {
                terms: Some(kimi_code_terms),
                ..Had::by_key(
                    "kimi-code-key",
                    "Kimi Code (kimi.com)",
                    "https://api.kimi.com/coding/v1",
                )
            },
            Had {
                terms: Some(kimi_code_terms),
                ..Had::by_key(
                    "kimi-code-ai-key",
                    "Kimi Code (kimi.ai)",
                    "https://api.kimi.ai/coding/v1",
                )
            },
        ],
    ),
    Service {
        seals: Seals::Account,
        words: |_| Words::Responses(""),
        ..chats(
            Server {
                first: &["muse-spark"],
                ..Server::hosted("meta", "Meta")
            },
            "Meta Muse",
            &[Had::by_key("meta-key", "Meta", "https://api.meta.ai/v1")],
        )
    },
    Service {
        seals: Seals::Model,
        words: |_| ANTHROPIC,
        ..chats(
            Server {
                lists: At::Base("/v1/models"),
                talks: |row| converses(row, &["hailuo", "music"]),
                first: &["MiniMax-M"],
                ..Server::hosted("minimax", "MiniMax")
            },
            "MiniMax",
            &[
                Had::by_key("minimax-key", "MiniMax", "https://api.minimax.io"),
                Had::by_key(
                    "minimax-china-key",
                    "MiniMax China",
                    "https://api.minimaxi.com",
                ),
            ],
        )
    },
    chats(
        Server {
            talks: |row| {
                let does = &row["capabilities"];
                does["completion_chat"] == true
                    && does["function_calling"] != false
                    && converses(row, &[])
            },
            first: &["mistral-large-latest", "mistral-medium-latest"],
            length: "max_tokens",
            call_id: nine_letters,
            asks_for_usage: false,
            ..Server::hosted("mistral", "Mistral AI")
        },
        "Mistral",
        &[Had::by_key(
            "mistral-key",
            "Mistral",
            "https://api.mistral.ai/v1",
        )],
    ),
    chats(
        Server {
            first: &["kimi-k*pro", "kimi-k"],
            length: "max_tokens",
            ..Server::hosted("moonshot", "Moonshot AI")
        },
        "Kimi",
        &[
            Had::by_key("moonshot-key", "Kimi", "https://api.moonshot.ai/v1"),
            Had::by_key(
                "moonshot-china-key",
                "Kimi China",
                "https://api.moonshot.cn/v1",
            ),
        ],
    ),
    chats(
        Server {
            talks: |row| {
                let others = [
                    "clip",
                    "decider",
                    "decision",
                    "detector",
                    "gliner",
                    "starcoder",
                    "translate",
                ];
                converses(row, &others)
            },
            first: &["nvidia/nemotron-*super", "nvidia/nemotron-*ultra"],
            headers: &[("nvcf-poll-seconds", "3600")],
            length: "max_tokens",
            ..Server::hosted("nvidia", "NVIDIA")
        },
        "NVIDIA",
        &[Had::by_key(
            "nvidia-key",
            "NVIDIA",
            "https://integrate.api.nvidia.com/v1",
        )],
    ),
    Service {
        seals: Seals::Account,
        words: zen_words,
        ..chats(
            opencode("opencode", "OpenCode", "/zen/v1/models", |row| {
                takes(row, zen_words)
            }),
            "OpenCode Zen",
            &[Had::by_key(
                "opencode-key",
                "OpenCode Zen",
                "https://opencode.ai/inference",
            )],
        )
    },
    Service {
        seals: Seals::Account,
        words: go_words,
        ..chats(
            opencode("opencode-go", "OpenCode", "/zen/go/v1/models", |row| {
                takes(row, go_words)
            }),
            "OpenCode Go",
            &[Had::by_key(
                "opencode-go-key",
                "OpenCode Go",
                "https://opencode.ai/inference/go",
            )],
        )
    },
    chats(
        Server {
            lists: At::Base("/models/user"),
            talks: |row| {
                row["architecture"]["output_modalities"] == json!(["text"])
                    && has(row, "supported_parameters", "tools")
                    && converses(row, &[":batch"])
            },
            first: &["moonshotai/kimi-k*pro", "moonshotai/kimi-k"],
            session: Some("x-session-id"),
            reasoning: |_| Reasoning::Sent("reasoning"),
            says: says::openrouter,
            ..Server::hosted("openrouter", "OpenRouter")
        },
        "OpenRouter",
        &[
            Had {
                by: By::Page {
                    page: "https://openrouter.ai/auth",
                    key: "https://openrouter.ai/api/v1/auth/keys",
                    back: "http://localhost:1456/auth/callback",
                },
                ..Had::by_key("openrouter", "OpenRouter", "https://openrouter.ai/api/v1")
            },
            Had::by_key(
                "openrouter-key",
                "OpenRouter",
                "https://openrouter.ai/api/v1",
            ),
        ],
    ),
    chats(
        Server {
            talks: |row| converses(row, &["happyhorse"]),
            first: &["qwen*max", "qwen"],
            says: says::enable_thinking,
            ..Server::hosted("qwen", "Alibaba")
        },
        "Qwen",
        &[
            Had::by_key(
                "qwen-plan-key",
                "Qwen token plan",
                "https://token-plan.maas.qwencloudapi.com/compatible-mode/v1",
            ),
            Had::by_key(
                "qwen-plan-china-key",
                "Qwen token plan China",
                "https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1",
            ),
        ],
    ),
    chats(
        Server {
            talks: |row| row["type"] == "chat" && converses(row, &[]),
            first: &["moonshotai/Kimi-K"],
            length: "max_tokens",
            says: says::reasoning_enabled,
            ..Server::hosted("together", "Together AI")
        },
        "Together AI",
        &[Had::by_key(
            "together-key",
            "Together AI",
            "https://api.together.ai/v1",
        )],
    ),
    chats(
        Server {
            talks: |row| row["type"] == "language" && converses(row, &["-batch"]),
            first: &["zai/glm-"],
            reasoning: |_| Reasoning::Sent("reasoning"),
            says: says::vercel,
            ..Server::hosted("vercel", "Vercel")
        },
        "Vercel AI Gateway",
        &[Had::by_key(
            "vercel-key",
            "Vercel AI Gateway",
            "https://ai-gateway.vercel.sh/v1",
        )],
    ),
    Service {
        seals: Seals::Account,
        words: |_| Words::Gemini(""),
        known: &[
            Known {
                id: "gemini-4-argon",
                name: "Gemini 4 Argon",
                window: 1_048_576,
            },
            Known {
                id: "gemini-4-carbon",
                name: "Gemini 4 Carbon",
                window: 1_048_576,
            },
            Known {
                id: "gemini-4-hydrogen",
                name: "Gemini 4 Hydrogen",
                window: 1_048_576,
            },
            Known {
                id: "gemini-4-neon",
                name: "Gemini 4 Neon",
                window: 1_048_576,
            },
            Known {
                id: "gemini-helium",
                name: "Gemini Helium",
                window: 1_048_576,
            },
            Known {
                id: "gemini-3.8-flash",
                name: "Gemini 3.8 Flash",
                window: 1_048_576,
            },
            Known {
                id: "gemini-3.5-flash-lite",
                name: "Gemini 3.5 Flash Lite",
                window: 1_048_576,
            },
        ],
        ..chats(
            Server::hosted("vertex-ai", "Google Cloud"),
            "Vertex AI",
            &[Had {
                by: By::KeyIn("x-goog-api-key"),
                ..Had::by_key(
                    "vertex-ai-key",
                    "Vertex AI",
                    "https://aiplatform.googleapis.com/v1/publishers/google",
                )
            }],
        )
    },
    Service {
        seals: Seals::Account,
        words: |_| Words::Responses(""),
        ..chats(
            Server {
                talks: |row| converses(row, &["-4.20", "multi-agent"]),
                first: &["grok-"],
                ..Server::hosted("xai", "xAI")
            },
            "Grok",
            &[Had::by_key("xai-key", "xAI", "https://api.x.ai/v1")],
        )
    },
    chats(
        Server {
            talks: |row| converses(row, &["asr"]),
            first: &["mimo-v*pro", "mimo-v"],
            reasoning: always_reasoning_content,
            says: says::thinking,
            ..Server::hosted("xiaomi", "Xiaomi")
        },
        "Xiaomi MiMo",
        &[
            Had::by_key("xiaomi-key", "Xiaomi MiMo", "https://api.xiaomimimo.com/v1"),
            Had::by_key(
                "xiaomi-plan-europe-key",
                "MiMo token plan Europe",
                "https://token-plan-ams.xiaomimimo.com/v1",
            ),
            Had::by_key(
                "xiaomi-plan-singapore-key",
                "MiMo token plan Singapore",
                "https://token-plan-sgp.xiaomimimo.com/v1",
            ),
            Had::by_key(
                "xiaomi-plan-china-key",
                "MiMo token plan China",
                "https://token-plan-cn.xiaomimimo.com/v1",
            ),
        ],
    ),
    chats(
        Server {
            talks: |row| converses(row, &["cogview", "vidu"]),
            first: &["glm-"],
            reasoning: |_| Reasoning::Sent("reasoning_content"),
            length: "max_tokens",
            says: says::thinking_kept,
            ..Server::hosted("zai", "Z.ai")
        },
        "Z.ai GLM",
        &[
            Had::by_key(
                "zai-plan-key",
                "Z.ai coding plan",
                "https://api.z.ai/api/coding/paas/v4",
            ),
            Had::by_key("zai-key", "Z.ai", "https://api.z.ai/api/paas/v4"),
            Had::by_key(
                "zai-plan-china-key",
                "Z.ai coding plan China",
                "https://open.bigmodel.cn/api/coding/paas/v4",
            ),
        ],
    ),
];
