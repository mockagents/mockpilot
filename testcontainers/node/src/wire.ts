import { StubMapping } from "./types";
type ObjectValue = Record<string, any>;

function matcher(value: ObjectValue): ObjectValue {
  const names: Record<string, string> = { equalTo: "EqualTo", matches: "Matches", contains: "Contains", equalToJson: "EqualToJson", matchesJsonPath: "MatchesJsonPath" };
  if ("type" in value) {
    if (Object.keys(names).some(name => name in value)) throw new Error("Do not combine native and convenience matchers");
    return value;
  }
  const keys = Object.keys(value);
  if (keys.length !== 1 || !names[keys[0]]) throw new Error("Use one matcher or a native tagged pattern");
  const key = keys[0];
  let content = value[key];
  if (key === "equalToJson") content = { json: typeof content === "string" ? JSON.parse(content) : content, ignore_extra_elements: false, ignore_array_order: false };
  return { type: names[key], value: content };
}

/** Convert the original convenience fields without changing native definitions. */
export function normalizeStub(stub: StubMapping): ObjectValue {
  const result = JSON.parse(JSON.stringify(stub)) as ObjectValue;
  result.id ??= "00000000-0000-0000-0000-000000000000";
  const request = result.request;
  const urls: Record<string, string> = { urlPath: "UrlPath", urlPathPattern: "UrlPathRegex", urlPattern: "UrlRegex" };
  const selected = Object.keys(urls).filter(name => name in request);
  if (selected.length + Number("url" in request) > 1) throw new Error("Specify only one URL matcher");
  if (selected.length) {
    const name = selected[0];
    request.url = { type: urls[name], value: request[name] };
    delete request[name];
  }
  request.url ??= { type: "Any" };
  if ("queryParameters" in request) {
    if ("queryParams" in request) throw new Error("Specify queryParams or queryParameters, not both");
    request.queryParams = request.queryParameters;
    delete request.queryParameters;
  }
  for (const field of ["headers", "queryParams", "cookies", "pathParams"]) {
    if (request[field]) request[field] = Object.fromEntries(Object.entries(request[field]).map(([key, value]) => [key, matcher(value as ObjectValue)]));
  }
  if (request.bodyPatterns) request.bodyPatterns = request.bodyPatterns.map(matcher);
  const response = result.response;
  if ("bodyFileName" in response) {
    if ("body" in response) throw new Error("Specify body or bodyFileName, not both");
    response.body = { type: "File", value: response.bodyFileName };
    delete response.bodyFileName;
  } else if (typeof response.body === "string") response.body = { type: "Literal", value: response.body };
  if (response.headers) response.headers = Object.fromEntries(Object.entries(response.headers).map(([key, value]) => [key, typeof value === "string" ? [value] : value]));
  if ("fixedDelayMilliseconds" in response) {
    if ("delay" in response) throw new Error("Specify delay or fixedDelayMilliseconds, not both");
    response.delay = { type: "Fixed", milliseconds: response.fixedDelayMilliseconds };
    delete response.fixedDelayMilliseconds;
  }
  const scenarios: Record<string, string> = { scenarioName: "name", requiredScenarioState: "requiredState", newScenarioState: "newState" };
  if (Object.keys(scenarios).some(name => name in result)) {
    if (result.scenario || !result.scenarioName) throw new Error("Legacy scenario fields require scenarioName and no native scenario");
    result.scenario = {};
    for (const [name, target] of Object.entries(scenarios)) if (name in result) {
      result.scenario[target] = result[name];
      delete result[name];
    }
  }
  return result;
}
