// SPDX-License-Identifier: GPL-2.0-only
package provider

import (
	"fmt"
	"strings"
)

// configuration data structures

// Create a context-bound ID.
func makeContextualID(contextName, name string) string {
	id := fmt.Sprintf("%s/%s", contextName, name)
	return id
}

// Parse a context-bound ID into separation context and object name
func parseContextualID(id string) (string, string, error) {
	// this is identical to Kubernetes' `idParts()` function, since they're
	// conceptually the same and there's no room to improve and no reason to deviate
	parts := strings.Split(id, "/")
	if len(parts) != 2 {
		err := fmt.Errorf("unexpected ID format: %q, expected %q", id, "contextname/name")
		return "", "", err
	}
	return parts[0], parts[1], nil
}
