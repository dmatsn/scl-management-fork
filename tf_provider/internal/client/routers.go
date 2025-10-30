// SPDX-License-Identifier: GPL-2.0-only
package client

import (
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
)

////////////////////////////////////////////////////////////////////////////////
// Interfaces for interacting with the router API.

type RoutersGetter interface {
	Routers(separationContext string) RouterInterface
}

type RouterInterface interface {
	Create(router Router) (*Router, error)
	Update(router Router) (*Router, error)
	Delete(name string) error
	Get(name string) (*Router, error)
}

////////////////////////////////////////////////////////////////////////////////
// Implementation of the router interfaces on top of a `Client` struct.

type routers struct {
	client *Client
	sc     string
}

func newRouters(c *Client, sc string) *routers {
	return &routers{
		client: c,
		sc:     sc,
	}
}

func (r *routers) Create(router Router) (*Router, error) {
	// marshal data
	rb, err := json.Marshal(router)
	if err != nil {
		return nil, err
	}

	url := fmt.Sprintf("%s/api/v1/scs/%s/routers", r.client.BaseURL, r.sc)
	req, err := http.NewRequest("POST", url, strings.NewReader(string(rb)))
	if err != nil {
		return nil, err
	}

	req.Header.Set("Content-Type", "application/json")
	response, err := r.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	// TODO: wait/poll for system to accept new resource

	newRouter := Router{}
	err = json.Unmarshal(response.Body, &newRouter)
	if err != nil {
		return nil, err
	}

	return &newRouter, nil
}

func (r *routers) Update(router Router) (*Router, error) {
	rb, err := json.Marshal(router)
	if err != nil {
		return nil, err
	}

	url := fmt.Sprintf("%s/api/v1/scs/%s/routers/%s", r.client.BaseURL, r.sc, router.Name)
	req, err := http.NewRequest("PUT", url, strings.NewReader(string(rb)))
	if err != nil {
		return nil, err
	}

	req.Header.Set("Content-Type", "application/json")
	response, err := r.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	newRouter := Router{}
	err = json.Unmarshal(response.Body, &newRouter)
	if err != nil {
		return nil, err
	}

	return &newRouter, nil
}

func (r *routers) Delete(name string) error {
	url := fmt.Sprintf("%s/api/v1/scs/%s/routers/%s", r.client.BaseURL, r.sc, name)

	req, err := http.NewRequest("DELETE", url, nil)
	if err != nil {
		return err
	}

	response, err := r.client.doRequest(req)
	if err != nil {
		return err
	}

	// 404 is ok; deleting is successful if the resource doesn't exist after the operation
	if response.Status >= 400 && response.Status != 404 {
		return fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	return nil
}

func (r *routers) Get(name string) (*Router, error) {
	url := fmt.Sprintf("%s/api/v1/scs/%s/routers/%s", r.client.BaseURL, r.sc, name)

	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return nil, err
	}

	response, err := r.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	router := Router{}
	err = json.Unmarshal(response.Body, &router)
	if err != nil {
		return nil, err
	}

	return &router, nil
}
