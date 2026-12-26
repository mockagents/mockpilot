package mockpilot

import (
	"encoding/json"
	"fmt"
)

func canonicalMatcher(m StringMatcher) (map[string]interface{}, error) {
	if m.Type != "" {
		if m.EqualTo != "" || m.Matches != "" || m.Contains != "" || m.EqualToJSON != "" || m.MatchesJSONPath != "" {
			return nil, fmt.Errorf("do not combine native and convenience matchers")
		}
		result := map[string]interface{}{"type": m.Type}
		if m.Value != nil {
			result["value"] = m.Value
		}
		return result, nil
	}
	values := []struct{ name, value string }{
		{"EqualTo", m.EqualTo}, {"Matches", m.Matches}, {"Contains", m.Contains},
		{"EqualToJson", m.EqualToJSON}, {"MatchesJsonPath", m.MatchesJSONPath},
	}
	chosen := "EqualTo"
	var content interface{} = ""
	found := 0
	for _, entry := range values {
		if entry.value == "" {
			continue
		}
		chosen, content = entry.name, entry.value
		found++
	}
	if found > 1 {
		return nil, fmt.Errorf("use one matcher or a native tagged pattern")
	}
	if chosen == "EqualToJson" {
		var value interface{}
		if err := json.Unmarshal([]byte(m.EqualToJSON), &value); err != nil {
			return nil, err
		}
		content = map[string]interface{}{"json": value, "ignore_extra_elements": false, "ignore_array_order": false}
	}
	return map[string]interface{}{"type": chosen, "value": content}, nil
}

func canonicalStub(stub StubMapping) (map[string]interface{}, error) {
	request := map[string]interface{}{"url": map[string]interface{}{"type": "Any"}}
	if stub.Request.Method != "" {
		request["method"] = stub.Request.Method
	}
	count := 0
	for _, entry := range []struct{ name, value string }{
		{"UrlPath", stub.Request.URLPath}, {"UrlPathRegex", stub.Request.URLPathPattern}, {"UrlRegex", stub.Request.URLPattern},
	} {
		if entry.value != "" {
			request["url"] = map[string]interface{}{"type": entry.name, "value": entry.value}
			count++
		}
	}
	if count > 1 {
		return nil, fmt.Errorf("specify only one URL matcher")
	}
	for name, source := range map[string]map[string]StringMatcher{"headers": stub.Request.Headers, "queryParams": stub.Request.QueryParameters} {
		if len(source) == 0 {
			continue
		}
		target := map[string]interface{}{}
		for key, pattern := range source {
			value, err := canonicalMatcher(pattern)
			if err != nil {
				return nil, err
			}
			target[key] = value
		}
		request[name] = target
	}
	if len(stub.Request.BodyPatterns) > 0 {
		patterns := []interface{}{}
		for _, pattern := range stub.Request.BodyPatterns {
			value, err := canonicalMatcher(pattern)
			if err != nil {
				return nil, err
			}
			patterns = append(patterns, value)
		}
		request["bodyPatterns"] = patterns
	}
	response := map[string]interface{}{}
	if stub.Response.Status != 0 {
		response["status"] = stub.Response.Status
	}
	if stub.Response.JSONBody != nil {
		if stub.Response.Body != "" || stub.Response.BodyFileName != "" {
			return nil, fmt.Errorf("specify only one response body")
		}
		response["body"] = map[string]interface{}{"type": "Json", "value": stub.Response.JSONBody}
	} else if stub.Response.BodyFileName != "" {
		if stub.Response.Body != "" {
			return nil, fmt.Errorf("specify body or bodyFileName, not both")
		}
		response["body"] = map[string]interface{}{"type": "File", "value": stub.Response.BodyFileName}
	} else {
		response["body"] = map[string]interface{}{"type": "Literal", "value": stub.Response.Body}
	}
	if len(stub.Response.Headers) > 0 {
		headers := map[string][]string{}
		for key, value := range stub.Response.Headers {
			headers[key] = []string{value}
		}
		response["headers"] = headers
	}
	if stub.Response.FixedDelayMilliseconds < 0 {
		return nil, fmt.Errorf("delay must be nonnegative")
	}
	if stub.Response.FixedDelayMilliseconds != 0 {
		response["delay"] = map[string]interface{}{"type": "Fixed", "milliseconds": stub.Response.FixedDelayMilliseconds}
	}
	if stub.Response.Fault != "" {
		response["fault"] = stub.Response.Fault
	}
	result := map[string]interface{}{"id": "00000000-0000-0000-0000-000000000000", "request": request, "response": response}
	if stub.Name != "" {
		result["name"] = stub.Name
	}
	if stub.Priority != 0 {
		result["priority"] = stub.Priority
	}
	if stub.ScenarioName != "" {
		scenario := map[string]interface{}{"name": stub.ScenarioName}
		if stub.RequiredScenarioState != "" {
			scenario["requiredState"] = stub.RequiredScenarioState
		}
		if stub.NewScenarioState != "" {
			scenario["newState"] = stub.NewScenarioState
		}
		result["scenario"] = scenario
	} else if stub.RequiredScenarioState != "" || stub.NewScenarioState != "" {
		return nil, fmt.Errorf("scenario states require ScenarioName")
	}
	return result, nil
}
