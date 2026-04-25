# JS-Rust Engine AI & MCP 原生集成指南

本引擎不仅集成了各家官方 SDK 风格的调用方式，还完全实现了 **Vercel AI SDK (ai-sdk.dev)** 的统一调用特性，包括文本生成、对象生成、流式输出以及工具调用。

## 1. 统一调用 (Vercel AI SDK 风格)

所有的提供商及核心方法均挂载在 `ai` 全局对象下，其 API 设计深度对齐 Vercel AI SDK，您无需再为不同大模型编写不同的解析逻辑。

### 核心特性可用列表
- `ai.generateText`: 文本生成（支持 Tools）。
- `ai.streamText`: 流式文本生成（返回标准的 AsyncIterable）。
- `ai.generateObject`: 结构化 JSON 对象生成。
- `ai.streamObject`: 流式对象生成。

### 支持的模型提供商
- `ai.openai('gpt-4o')`
- `ai.anthropic('claude-3-5-sonnet-20240620')`
- `ai.google('gemini-1.5-flash')`

### 1.1 文本生成 (generateText)

```javascript
const { text, toolCalls } = await ai.generateText({
    model: ai.openai('gpt-4o'),
    system: "你是一个天气助手。",
    prompt: "上海今天天气如何？",
    tools: {
        getWeather: {
            description: "获取指定城市的天气",
            parameters: {
                type: "object",
                properties: { location: { type: "string" } }
            }
        }
    }
});

print("生成结果:", text);
if (toolCalls) {
    print("模型请求调用工具:", toolCalls[0].toolName, toolCalls[0].args);
}
```

### 1.2 流式文本生成 (streamText)

```javascript
const { textStream } = await ai.streamText({
    model: ai.anthropic('claude-3-5-sonnet-20240620'),
    prompt: "讲一个很短的科幻故事。"
});

// 支持标准 for await ... of 语法 (若引擎环境支持)
// 也可以使用原生的 async iterator 手动迭代:
async function readStream() {
    while (true) {
        const { value, done } = await textStream.next();
        if (done) break;
        print("Delta:", value);
    }
}
readStream();
```

### 1.3 结构化对象生成 (generateObject)

引擎自动处理 `response_format: { type: "json_object" }` 并返回解析后的原生 JS 对象。

```javascript
const { object } = await ai.generateObject({
    model: ai.openai('gpt-4o'),
    prompt: "生成三个男生的英文名，输出 JSON 格式 { names: ['A', 'B', 'C'] }"
});

print("名字列表:", object.names[0], object.names[1], object.names[2]);
```

## 2. 原生官方 SDK 风格支持

如果您依然偏好各家官方 SDK 的写法，我们同样提供了支持，它们与 Vercel 风格并存且互不干扰。

### OpenAI
```javascript
const openai = new ai.OpenAI({ apiKey: "..." });
openai.chat.completions.create({ ... }).then(res => print(res));
```

### Google Gemini
```javascript
const genAI = new ai.GoogleGenerativeAI("...");
const model = genAI.getGenerativeModel({ model: "gemini-1.5-flash" });
model.generateContent("你好！").then(res => print(res));
```

### Anthropic Claude
```javascript
const anthropic = new ai.Anthropic({ apiKey: "..." });
anthropic.messages.create({ ... }).then(res => print(res));
```

## 3. MCP (Model Context Protocol)

引擎原生提供 `mcp.callTool` 接口：

```javascript
mcp.callTool("weather-server", "get_weather", {
    location: "Shanghai"
}).then(result => {
    print("工具执行结果:", result.data.message);
});
```

## 4. 实现细节与安全

*   **API 密钥管理**: 统一步骤既支持读取环境变量（`OPENAI_API_KEY`, `GEMINI_API_KEY`, `ANTHROPIC_API_KEY`），也支持通过 Provider 工厂传入。
*   **非阻塞架构**: 无论流式还是普通生成，均运行于 Rust 独立线程，微任务队列进行协调，确保 JS 引擎的高并发安全与丝滑运行。
