"""Translate the original convenience API into MockPilot's tagged wire schema."""
from copy import deepcopy
import json
from typing import Any


def _matcher(value: dict[str, Any]) -> dict[str, Any]:
    names = {"equalTo": "EqualTo", "matches": "Matches", "contains": "Contains",
             "equalToJson": "EqualToJson", "matchesJsonPath": "MatchesJsonPath"}
    if "type" in value:
        if any(name in value for name in names):
            raise ValueError("Do not combine native and convenience matchers")
        return value
    if len(value) != 1 or next(iter(value), None) not in names:
        raise ValueError("Use one matcher or a native tagged pattern")
    key, content = next(iter(value.items()))
    if key == "equalToJson":
        content = {"json": json.loads(content) if isinstance(content, str) else content,
                   "ignore_extra_elements": False, "ignore_array_order": False}
    return {"type": names[key], "value": content}


def normalize_stub(stub: dict[str, Any]) -> dict[str, Any]:
    """Accept native tagged definitions and documented legacy convenience fields."""
    result = deepcopy(stub)
    result.setdefault("id", "00000000-0000-0000-0000-000000000000")
    request = result["request"]
    urls = {"urlPath": "UrlPath", "urlPathPattern": "UrlPathRegex", "urlPattern": "UrlRegex"}
    selected = [name for name in urls if name in request]
    if len(selected) + ("url" in request) > 1:
        raise ValueError("Specify only one URL matcher")
    if selected:
        name = selected[0]
        request["url"] = {"type": urls[name], "value": request.pop(name)}
    request.setdefault("url", {"type": "Any"})
    if "queryParameters" in request:
        if "queryParams" in request:
            raise ValueError("Specify queryParams or queryParameters, not both")
        request["queryParams"] = request.pop("queryParameters")
    for field in ("headers", "queryParams", "cookies", "pathParams"):
        if field in request:
            request[field] = {key: _matcher(value) for key, value in request[field].items()}
    if "bodyPatterns" in request:
        request["bodyPatterns"] = [_matcher(value) for value in request["bodyPatterns"]]
    response = result["response"]
    if "bodyFileName" in response:
        if "body" in response:
            raise ValueError("Specify body or bodyFileName, not both")
        response["body"] = {"type": "File", "value": response.pop("bodyFileName")}
    elif isinstance(response.get("body"), str):
        response["body"] = {"type": "Literal", "value": response["body"]}
    if "headers" in response:
        response["headers"] = {key: [value] if isinstance(value, str) else value
                               for key, value in response["headers"].items()}
    if "fixedDelayMilliseconds" in response:
        if "delay" in response:
            raise ValueError("Specify delay or fixedDelayMilliseconds, not both")
        response["delay"] = {"type": "Fixed", "milliseconds": response.pop("fixedDelayMilliseconds")}
    names = {"scenarioName": "name", "requiredScenarioState": "requiredState", "newScenarioState": "newState"}
    if any(name in result for name in names):
        if "scenario" in result or not result.get("scenarioName"):
            raise ValueError("Legacy scenario fields require scenarioName and no native scenario")
        result["scenario"] = {target: result.pop(name) for name, target in names.items() if name in result}
    return result
