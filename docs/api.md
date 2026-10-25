<!-- Written by tools/api-reference.mjs from rust/api/openapi.json; edit those, not this. -->

# MorphScreen API reference

Version 0.1.0, at https://api.morphscreen.com. The description itself is served at `GET /v1/openapi.json`.

MorphScreen turns a model's answer into UI written in one format, checked by the core as it streams and repaired when it breaks a rule. Our own key goes in `X-MorphScreen-Key`. The model is included on paid plans (and 100 calls a month on the free one): leave out `Authorization` and the call runs deepseek/deepseek-v4-flash on our OpenRouter key, reasoning off, at most about 8,000 tokens of conversation in and 4,000 out. To run any other model, send your own OpenRouter key as `Authorization: Bearer sk-or-...`; it's passed to OpenRouter and never kept.

Three ways in: `/v1/chat/completions` speaks OpenAI's and OpenRouter's chat format, so an app already on either switches by its base URL and one header; `/v1/ui` is an AG-UI run, what the MorphScreen SDKs read; `/v1/render` draws an answer you already have, with no model.

The options ride in one shape everywhere (`morphscreen` in a chat completion, `forwardedProps` in an AG-UI run, the body of a render): `packs`, `components`, `image_hosts`, `output`, `repair`.

Errors come as `{"error": {"code": <HTTP status>, "message", "type": <our reason>, "metadata": {"error_type", "reason"}}}`, a shape both OpenAI's and OpenRouter's SDKs read; inside a stream, a failure is an `error` on a chunk, or an AG-UI `RUN_ERROR`.

## Keys

- `Authorization: Bearer ...` (openRouterKey): Your own OpenRouter key (`sk-or-...`), for any model: the model runs on it. Left out, the call runs the model included in your plan on ours. Passed to OpenRouter and nowhere else; never stored or logged.
- `X-MorphScreen-Key` (morphscreenKey): Your MorphScreen key (ms_live_...): the call counts against your plan. Shown once when made; only its hash is kept.

## Operations

### POST /v1/chat/completions

A chat completion in our format, OpenAI's and OpenRouter's request and response.

Keys: `openRouterKey` and `morphscreenKey`, or `morphscreenKey`.

Body: [ChatCompletionRequest](#chatcompletionrequest).

| Status | What comes back |
|---|---|
| 200 | The answer whole, or with stream true as server-sent events: chat.completion.chunk after chunk, the last with finish_reason and morphscreen (and the repaired text when a repair was needed), a usage chunk when asked, then `data: [DONE]`. ([ChatCompletion](#chatcompletion); events, each [ChatCompletionChunk](#chatcompletionchunk)) |
| 400 | The request can't be run as written; model_needs_your_key: a model other than the included one, asked for without your own OpenRouter key. ([Error](#error)) |
| 401 | No key, or one turned down: your MorphScreen key (morphscreen_key_required, morphscreen_key_invalid) or your OpenRouter key (openrouter_key_required, openrouter_key_invalid). ([Error](#error)) |
| 402 | This month's calls on your plan are used (plan_quota_reached), a paid plan's month and as many again as extra (extra_limit_reached), the free plan's calls with the model included (included_calls_used, or included_calls_paused while our credit is low), or the OpenRouter account is out of credit (openrouter_out_of_credit). ([Error](#error)) |
| 403 | The account is suspended (account_suspended), or the model's moderation refused the request (model_refused). ([Error](#error)) |
| 404 | No such model. ([Error](#error)) |
| 413 | The body is over 1 MB (payload_too_large), or a call with the model included has more than about 8,000 tokens of conversation (conversation_too_long). ([Error](#error)) |
| 429 | A limit reached, with Retry-After saying how long to wait: requests a minute (rate_limited), answers at once (too_many_streams), the free tier's day (daily_limit_reached), renders this month (render_limit_reached), or OpenRouter's own (openrouter_rate_limited). ([Error](#error)) |
| 502 | The model failed or couldn't be reached, after the retries. ([Error](#error)) |
| 503 | Accounts can't be read just now; try again. ([Error](#error)) |
| 504 | The model took too long to start. ([Error](#error)) |

### POST /v1/ui

An AG-UI run (protocol 1.0), what the MorphScreen SDKs read.

Keys: `openRouterKey` and `morphscreenKey`, or `morphscreenKey`.

Body: [RunAgentInput](#runagentinput).

| Status | What comes back |
|---|---|
| 200 | Server-sent events: AG-UI events (output agui), or the core's ops (output ops). (events, each [AguiEvent](#aguievent) or [Op](#op)) |
| 400 | The request can't be run as written; model_needs_your_key: a model other than the included one, asked for without your own OpenRouter key. ([Error](#error)) |
| 401 | No key, or one turned down: your MorphScreen key (morphscreen_key_required, morphscreen_key_invalid) or your OpenRouter key (openrouter_key_required, openrouter_key_invalid). ([Error](#error)) |
| 402 | This month's calls on your plan are used (plan_quota_reached), a paid plan's month and as many again as extra (extra_limit_reached), the free plan's calls with the model included (included_calls_used, or included_calls_paused while our credit is low), or the OpenRouter account is out of credit (openrouter_out_of_credit). ([Error](#error)) |
| 403 | The account is suspended (account_suspended), or the model's moderation refused the request (model_refused). ([Error](#error)) |
| 404 | No such model. ([Error](#error)) |
| 413 | The body is over 1 MB (payload_too_large), or a call with the model included has more than about 8,000 tokens of conversation (conversation_too_long). ([Error](#error)) |
| 429 | A limit reached, with Retry-After saying how long to wait: requests a minute (rate_limited), answers at once (too_many_streams), the free tier's day (daily_limit_reached), renders this month (render_limit_reached), or OpenRouter's own (openrouter_rate_limited). ([Error](#error)) |
| 502 | The model failed or couldn't be reached, after the retries. ([Error](#error)) |
| 503 | Accounts can't be read just now; try again. ([Error](#error)) |
| 504 | The model took too long to start. ([Error](#error)) |

### POST /v1/render

An answer you already have, drawn again with no model.

Keys: `morphscreenKey`.

Body: [RenderRequest](#renderrequest).

| Status | What comes back |
|---|---|
| 200 | The answer as HTML, ops or the tree, with the core's verdict. ([RenderResponse](#renderresponse)) |
| 400 | The request can't be run as written; model_needs_your_key: a model other than the included one, asked for without your own OpenRouter key. ([Error](#error)) |
| 401 | No key, or one turned down: your MorphScreen key (morphscreen_key_required, morphscreen_key_invalid) or your OpenRouter key (openrouter_key_required, openrouter_key_invalid). ([Error](#error)) |
| 403 | The account is suspended (account_suspended), or the model's moderation refused the request (model_refused). ([Error](#error)) |
| 413 | The body is over 1 MB (payload_too_large), or a call with the model included has more than about 8,000 tokens of conversation (conversation_too_long). ([Error](#error)) |
| 429 | A limit reached, with Retry-After saying how long to wait: requests a minute (rate_limited), answers at once (too_many_streams), the free tier's day (daily_limit_reached), renders this month (render_limit_reached), or OpenRouter's own (openrouter_rate_limited). ([Error](#error)) |
| 503 | Accounts can't be read just now; try again. ([Error](#error)) |

### GET /v1/health

Whether the API is up.

| Status | What comes back |
|---|---|
| 200 | ok (`ok`) |

### GET /v1/openapi.json

This description.

| Status | What comes back |
|---|---|
| 200 | OpenAPI 3.1 (object) |

### GET /v1/media/images/{token}

A photo the API found for an answer, from our own host.

| Parameter | In | Type | What it is |
|---|---|---|---|
| `token` | path | string | Signed by the API; an answer's photo URLs carry it. |
| `w` | query | `330`, `500`, `960` | A smaller width, where the photo's host makes one. |

| Status | What comes back |
|---|---|
| 200 | The photo. (image/*) |
| 404 | No photo for that token. |
| 429 | Too many requests from one reader. |
| 502 | The photo's host failed, or sent something that isn't an image. |

### GET /v1/media/tiles/{z}/{x}/{y}

A map tile, from our own host.

| Parameter | In | Type | What it is |
|---|---|---|---|
| `z` | path | integer |  |
| `x` | path | integer |  |
| `y` | path | string | The tile's row, with .png. |

| Status | What comes back |
|---|---|
| 200 | The tile. (image/png) |
| 404 | No such tile. |
| 429 | Too many requests from one reader. |
| 502 | The tile server failed. |

### GET /v1/media/health

Whether the media service is up.

| Status | What comes back |
|---|---|
| 200 | ok (`ok`) |

## Schemas

### Options

How the answer is checked and what comes back.

| Field | Type | Required | What it is |
|---|---|---|---|
| `packs` | array of string |  | The core's packs to add: data, commerce, scheduling, media, docs, inputs, device, interactive, or all. Left out, every pack ("all"); [] for the core alone, a prompt about half as long. |
| `components` | array of object |  | Your own packs, in the shape of spec/packs/*.json; 256 KB at most. |
| `image_hosts` | array of string |  | Hosts the HTML's pictures may load from, besides our media origin. |
| `images` | array of [AppImage](#appimage) |  | Your own pictures, which the model shows by id. |
| `photos` | [PhotoKey](#photokey) |  |  |
| `output` | string |  | What comes back; each endpoint has its own choices. |
| `repair` | boolean |  | Repair an answer with errors, and give a blank one a fresh try. |

### Message

A chat message, as OpenAI and OpenRouter take it.

| Field | Type | Required | What it is |
|---|---|---|---|
| `role` | `system`, `developer`, `user`, `assistant`, `tool` | yes |  |
| `content` | string or array or null |  |  |

### ChatCompletionRequest

OpenAI's chat completion request. Every field not listed here (temperature, max_tokens, models, provider, reasoning...) goes to the model as you set it. DeepSeek V4 Flash answers with reasoning off unless you set `reasoning`.

| Field | Type | Required | What it is |
|---|---|---|---|
| `model` | string | yes | An OpenRouter model name, like deepseek/deepseek-v4-flash. |
| `messages` | array of [Message](#message) | yes |  |
| `stream` | boolean |  | Default false. |
| `stream_options` | object |  |  |
| `n` | `1` |  |  |
| `morphscreen` | [Options](#options) |  | output: text (the answer in our format, the default) or html (drawn by the core; not streamed). |

### Usage

Tokens and cost, OpenRouter's usage object as it came (its detail fields included).

| Field | Type | Required | What it is |
|---|---|---|---|
| `prompt_tokens` | integer | yes |  |
| `completion_tokens` | integer | yes |  |
| `total_tokens` | integer | yes |  |
| `cost` | number |  |  |

### Diagnostic

| Field | Type | Required | What it is |
|---|---|---|---|
| `line` | integer | yes |  |
| `class` | string | yes |  |
| `detail` | string | yes |  |
| `severity` | `error`, `note` | yes |  |

### Repair

How a repair went. In a stream's last chunk it also carries the repaired `text` and whether it is `valid`.

| Field | Type | Required | What it is |
|---|---|---|---|
| `repaired` | boolean | yes |  |
| `errors_before` | integer | yes |  |
| `errors_left` | integer |  |  |
| `rounds` | integer | yes |  |
| `nesting` | boolean | yes | Broken nesting mended with no model. |
| `ms` | integer | yes |  |
| `lines` | array of integer or array |  | The lines replaced, a number or [first, last]. |
| `why` | string |  |  |
| `provider` | string |  |  |
| `usage` | object |  |  |
| `text` | string |  |  |
| `valid` | boolean |  |  |

### Verdict

The core's word on the answer.

| Field | Type | Required | What it is |
|---|---|---|---|
| `valid` | boolean | yes |  |
| `truncated` | boolean | yes |  |
| `components` | integer | yes |  |
| `diagnostics` | array of [Diagnostic](#diagnostic) | yes |  |
| `repair` | [Repair](#repair) |  |  |

### ChatCompletion

Through OpenRouter, the id, model (a fallback's, when one answered) and provider are OpenRouter's own.

| Field | Type | Required | What it is |
|---|---|---|---|
| `id` | string | yes |  |
| `object` | `chat.completion` | yes |  |
| `created` | integer | yes |  |
| `model` | string | yes |  |
| `provider` | string |  |  |
| `system_fingerprint` | string or null | yes |  |
| `choices` | array of object | yes |  |
| `usage` | [Usage](#usage) |  |  |
| `morphscreen` | [Verdict](#verdict) | yes |  |

### ChatCompletionChunk

| Field | Type | Required | What it is |
|---|---|---|---|
| `id` | string | yes |  |
| `object` | `chat.completion.chunk` | yes |  |
| `created` | integer | yes |  |
| `model` | string | yes |  |
| `provider` | string |  |  |
| `system_fingerprint` | string or null |  |  |
| `choices` | array of object | yes |  |
| `usage` | [Usage](#usage) |  |  |
| `morphscreen` | [Verdict](#verdict) |  |  |
| `error` | [ErrorBody](#errorbody) |  |  |

### RunAgentInput

AG-UI's RunAgentInput (protocol 1.0). Tools aren't supported yet: `tools` must be empty.

| Field | Type | Required | What it is |
|---|---|---|---|
| `threadId` | string |  |  |
| `runId` | string |  |  |
| `messages` | array of object |  |  |
| `tools` | array |  |  |
| `state` | any |  |  |
| `context` | array |  |  |
| `forwardedProps` | object | yes | The model and the options. output: agui (AG-UI events, the default) or ops (the core's op stream). |

### AguiEvent

An AG-UI event: RUN_STARTED, TEXT_MESSAGE_START, TEXT_MESSAGE_CONTENT, TEXT_MESSAGE_END, then MESSAGES_SNAPSHOT when a repair put its answer in place, CUSTOM morphscreen.verdict and morphscreen.repair, and RUN_FINISHED; or RUN_ERROR.

| Field | Type | Required | What it is |
|---|---|---|---|
| `type` | `RUN_STARTED`, `TEXT_MESSAGE_START`, `TEXT_MESSAGE_CONTENT`, `TEXT_MESSAGE_END`, `MESSAGES_SNAPSHOT`, `CUSTOM`, `RUN_FINISHED`, `RUN_ERROR` | yes |  |
| `threadId` | string |  |  |
| `runId` | string |  |  |
| `messageId` | string |  |  |
| `delta` | string |  |  |
| `name` | `morphscreen.verdict`, `morphscreen.repair` |  |  |
| `value` | object |  |  |
| `messages` | array |  |  |
| `message` | string |  |  |
| `code` | string |  |  |

### Op

One op of the core's op stream (spec/format.md, Output). After an `event: reset` a repaired answer's ops start again from the top; a failure is an `event: error` with {code, message}.

| Field | Type | Required | What it is |
|---|---|---|---|
| `op` | `open`, `spans`, `node`, `close`, `diag`, `end` | yes |  |

### RenderRequest

An answer you already have, in our format, with the options. output: html (the default), ops or tree. Free, counted, within a fair-use limit.

| Field | Type | Required | What it is |
|---|---|---|---|
| `text` | string | yes |  |
| `packs` | array of string |  |  |
| `components` | array of object |  |  |
| `image_hosts` | array of string |  |  |
| `images` | array of [AppImage](#appimage) |  |  |
| `photos` | [PhotoKey](#photokey) |  |  |
| `output` | `html`, `ops`, `tree` |  |  |

### RenderResponse

One of html, ops or tree, as output asked, with the verdict.

| Field | Type | Required | What it is |
|---|---|---|---|
| `html` | string |  |  |
| `ops` | array of [Op](#op) |  |  |
| `tree` | object |  |  |
| `morphscreen` | [Verdict](#verdict) | yes |  |

### ErrorBody

| Field | Type | Required | What it is |
|---|---|---|---|
| `code` | integer | yes | The HTTP status (502, or 504 for a model that went quiet, inside a stream). |
| `message` | string | yes |  |
| `type` | string | yes | Our reason: invalid_json, model_required, model_not_found, openrouter_key_invalid, openrouter_out_of_credit, openrouter_rate_limited, payload_too_large, model_unavailable, model_error, model_timeout... |
| `metadata` | object | yes |  |

### Error

| Field | Type | Required | What it is |
|---|---|---|---|
| `error` | [ErrorBody](#errorbody) | yes |  |

### AppImage

One of your own pictures. The model shows it as ![alt](img:ID) and the API puts its URL and credit in; its host is allowed with it.

| Field | Type | Required | What it is |
|---|---|---|---|
| `id` | string | yes | Letters, digits, '-', '_' or '.'. |
| `url` | string | yes | Where it loads from, http(s). |
| `alt` | string |  | What it shows, told to the model. |
| `credit` | string |  | Shown under it, as written (Markdown links allowed). |

### PhotoKey

false: photo requests aren't searched for. Or your own key for one provider, searched after Wikimedia Commons in place of our Openverse, on your quota.

boolean or object or object or object.
