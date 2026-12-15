// Constantes del agente de IA.
// Proveedores en la nube: todos hablan la API compatible con OpenAI (/chat/completions), solo cambian la URL base, la API key y el modelo.
//   keySetting / modelSetting = (solo Grok, OpenAI y Gemini) claves antiguas de la tabla "settings", que se migran al grupo de IAs la primera vez.
//   temperature:false = no se envía "temperature" (los modelos GPT-5 y de razonamiento de OpenAI solo aceptan el valor por defecto).
//   free = nota sobre el plan gratuito (los límites cambian: compruébalos en la página del proveedor).
const PROVIDERS = {
  gemini:     { name: "Google Gemini",          base: "https://generativelanguage.googleapis.com/v1beta/openai", keysUrl: "https://aistudio.google.com/apikey",       model: "gemini-2.5-flash",                  keySetting: "ai_gemini_key", modelSetting: "ai_gemini_model", free: "Gratis (AI Studio): cada modelo tiene su propia cuota; añade varios (gemini-2.5-flash, gemini-2.5-flash-lite…) para rotar" },
  groq:       { name: "Groq",                   base: "https://api.groq.com/openai/v1",                          keysUrl: "https://console.groq.com/keys",            model: "openai/gpt-oss-120b",               free: "Gratis, muy rápido: ~30 pet./min y ~1.000/día; buenos modelos con herramientas (gpt-oss, llama-3.3-70b-versatile)" },
  openrouter: { name: "OpenRouter",             base: "https://openrouter.ai/api/v1",                            keysUrl: "https://openrouter.ai/keys",               model: "openai/gpt-oss-120b:free",          free: "Modelos «:free» sin tarjeta (~20 pet./min, ~50/día; 1.000/día tras recargar 10 $); no todos admiten herramientas" },
  cerebras:   { name: "Cerebras",               base: "https://api.cerebras.ai/v1",                              keysUrl: "https://cloud.cerebras.ai/",               model: "gpt-oss-120b",                      free: "Plan gratuito con muchos tokens diarios y velocidad enorme (los límites cambian: revísalos en su web)" },
  mistral:    { name: "Mistral AI",             base: "https://api.mistral.ai/v1",                               keysUrl: "https://console.mistral.ai/api-keys",      model: "mistral-small-latest",              free: "Plan «Experiment» gratuito (muchos tokens al mes; pide aceptar el uso de datos para entrenar)" },
  sambanova:  { name: "SambaNova",              base: "https://api.sambanova.ai/v1",                             keysUrl: "https://cloud.sambanova.ai/apis",          model: "Meta-Llama-3.3-70B-Instruct",       free: "Gratis con límites diarios (modelos Llama, gpt-oss, DeepSeek…)" },
  nvidia:     { name: "NVIDIA NIM",             base: "https://integrate.api.nvidia.com/v1",                     keysUrl: "https://build.nvidia.com/",                model: "meta/llama-3.3-70b-instruct",       free: "Créditos gratuitos para prototipos (Llama, Nemotron, DeepSeek…)" },
  grok:       { name: "Grok (xAI)",             base: "https://api.x.ai/v1",                                     keysUrl: "https://console.x.ai/",                    model: "grok-4.7",                          keySetting: "ai_key", modelSetting: "ai_grok_model", free: "De pago" },
  openai:     { name: "OpenAI (ChatGPT)",       base: "https://api.openai.com/v1",                               keysUrl: "https://platform.openai.com/api-keys",     model: "gpt-5-mini",                        keySetting: "ai_openai_key", modelSetting: "ai_openai_model", temperature: false, free: "De pago" },
};
const CLOUD = Object.keys(PROVIDERS);               // proveedores con URL conocida
const ALL = [...CLOUD, "ollama", "custom"];         // tipos que se pueden añadir al grupo de IAs (además de «Sin IA»)
const CUSTOM = { name: "Otra (compatible con OpenAI)", keysUrl: "", model: "", free: "Cualquier servicio con API compatible con OpenAI: DeepSeek, Together, Fireworks, LM Studio, vLLM… (indica la URL base, p. ej. https://api.deepseek.com/v1)" };
const DEF = { ollamaUrl: "http://localhost:11434", ollamaModel: "llama3.1", count: 20, period: "hour" };
const MAX_STEPS = 8, MAX_READ = 60000, MAX_WRITE = 1e6, MAX_HISTORY = 20, LLM_TIMEOUT = 120000, MAX_POOL = 12;

module.exports = { PROVIDERS, CLOUD, ALL, CUSTOM, DEF, MAX_STEPS, MAX_READ, MAX_WRITE, MAX_HISTORY, LLM_TIMEOUT, MAX_POOL };
