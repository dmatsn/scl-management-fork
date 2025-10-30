// SPDX-License-Identifier: GPL-2.0-only
package client

import (
	"encoding/json"
	"fmt"
	"net/http"
	"strings"
)

////////////////////////////////////////////////////////////////////////////////
// Interfaces for interacting with the VM API.

type VMsGetter interface {
	VMs(separationContext string) VMInterface
}

type VMInterface interface {
	List() ([]VM, error)
	Create(vm VM) (*VM, error)
	Update(vm VM) error
	Delete(name string) error
	Get(name string) (*VM, error)
}

////////////////////////////////////////////////////////////////////////////////
// Implementation of the VM interfaces on top of a `Client` struct.

type vms struct {
	client *Client
	sc     string
}

func newVMs(c *Client, sc string) *vms {
	return &vms{
		client: c,
		sc:     sc,
	}
}

func (v *vms) Create(vm VM) (*VM, error) {
	rb, err := json.Marshal(vm)
	if err != nil {
		return nil, err
	}

	url := fmt.Sprintf("%s/api/v1/scs/%s/vms", v.client.BaseURL, v.sc)
	req, err := http.NewRequest("POST", url, strings.NewReader(string(rb)))
	if err != nil {
		return nil, err
	}

	req.Header.Set("Content-Type", "application/json")
	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	newVM := VM{}
	err = json.Unmarshal(response.Body, &newVM)
	if err != nil {
		return nil, err
	}

	return &newVM, nil
}

func (v *vms) Update(vm VM) error {
	rb, err := json.Marshal(vm)
	if err != nil {
		return err
	}

	url := fmt.Sprintf("%s/api/v1/scs/%s/vms/%s", v.client.BaseURL, v.sc, vm.Name)
	req, err := http.NewRequest("PUT", url, strings.NewReader(string(rb)))
	if err != nil {
		return err
	}

	req.Header.Set("Content-Type", "application/json")
	response, err := v.client.doRequest(req)
	if err != nil {
		return err
	}

	if response.Status >= 400 {
		return fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	return nil
}

func (v *vms) Delete(name string) error {
	url := fmt.Sprintf("%s/api/v1/scs/%s/vms/%s", v.client.BaseURL, v.sc, name)
	req, err := http.NewRequest("DELETE", url, nil)
	if err != nil {
		return err
	}

	response, err := v.client.doRequest(req)
	if err != nil {
		return err
	}

	// 404 is ok; deleting is successful if the resource doesn't exist after the operation
	if response.Status >= 400 && response.Status != 404 {
		return fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	return nil
}

func (v *vms) Get(name string) (*VM, error) {
	url := fmt.Sprintf("%s/api/v1/scs/%s/vms/%s", v.client.BaseURL, v.sc, name)
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return nil, err
	}

	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	// "not found" is a valid response; the VM doesn't exist
	if response.Status == 404 {
		return nil, nil
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	vm := VM{}
	err = json.Unmarshal(response.Body, &vm)
	if err != nil {
		return nil, err
	}

	return &vm, nil
}

func (v *vms) List() ([]VM, error) {
	url := fmt.Sprintf("%s/api/v1/scs/%s/vms", v.client.BaseURL, v.sc)
	req, err := http.NewRequest("GET", url, nil)
	if err != nil {
		return nil, err
	}

	response, err := v.client.doRequest(req)
	if err != nil {
		return nil, err
	}

	if response.Status >= 400 {
		return nil, fmt.Errorf("status: %d, body: %s", response.Status, response.Body)
	}

	vms := []VM{}
	err = json.Unmarshal(response.Body, &vms)
	if err != nil {
		return nil, err
	}

	return vms, nil
}
