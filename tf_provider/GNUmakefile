PROVIDER_SOURCE_ADDRESS=terraform.scl.example/seven/infrastructure
VERSION=0.1
OS=linux
ARCH=amd64

BINARY_NAME = terraform-provider-seven
SHORT_NAME = seven

LOCAL_PLUGIN_DIR = ~/.terraform.d/plugins/${PROVIDER_SOURCE_ADDRESS}/${VERSION}/${OS}_${ARCH}/
DOC_PLUGIN_DIR = /tmp/tftmp/plugins/registry.terraform.io/hashicorp/${SHORT_NAME}/0.0.1/linux_amd64/

default: testacc

# Run acceptance tests.
.PHONY: testacc
testacc:
	TF_ACC=1 go test ./... -v $(TESTARGS) -timeout 120m

# Build and install the provider in a local directory.
install-dev:
	go build -o ${BINARY_NAME}
	mkdir -p ${LOCAL_PLUGIN_DIR}
	mv ${BINARY_NAME} ${LOCAL_PLUGIN_DIR}/terraform-provider-infrastructure

# Format the go source code.
fmt:
	gofmt -w .

# Generate provider documentation into docs folder.
gen-docs:
	go build -o ${BINARY_NAME}
	mkdir -p ${DOC_PLUGIN_DIR}
	mv ${BINARY_NAME} ${DOC_PLUGIN_DIR}/terraform-provider-${SHORT_NAME}
	go run github.com/hashicorp/terraform-plugin-docs/cmd/tfplugindocs \
		-provider-name=seven \
		-rendered-provider-name="SCL" \
		-examples-dir=examples \
		-rendered-website-dir=docs
