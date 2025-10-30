#!/usr/bin/env bash

# Generate private keys and certificates for mutual TLS (mTLS) communication
# between a client and server.

set -eo pipefail

OUTPUT_DIR=$1
if [[ -z "${OUTPUT_DIR}" ]]; then
    OUTPUT_DIR=certs
fi

echo "create key and certificate directory..."
mkdir -p "${OUTPUT_DIR}"
mkdir -p ./db 
touch ./db/index
echo "create key, certificate and index directory: DONE."

################################################################################
# Generate CA key and certificate

echo "generate CA key..."
openssl genpkey -quiet -out "${OUTPUT_DIR}"/ca.key -algorithm RSA -pkeyopt rsa_keygen_bits:2048
echo "generate CA key: DONE."

echo "generate self-signed CA certificate..."
openssl req -new -x509 -days 365 -config ca.cnf -key "${OUTPUT_DIR}"/ca.key -out "${OUTPUT_DIR}"/ca.crt -extensions v3_ext
echo "generate self-signed CA certificate: DONE."

################################################################################
# Generate keys, certificates and identities

generate_key_cert_id() {
    # Base name of the output file (extensions will be added).
    local FILENAME=$1

    # Base file name without extensions of .cnf config files in ./.
    local CONFIG_FILENAME=$2

    echo "generate $FILENAME key..."
    openssl genpkey -quiet -out "${OUTPUT_DIR}/${FILENAME}.key" -algorithm RSA -pkeyopt rsa_keygen_bits:2048
    echo "generate $FILENAME key: DONE."

    echo "generate $FILENAME certificate signing request (CSR)..."
    openssl req -new -config "${CONFIG_FILENAME}.cnf" -key "${OUTPUT_DIR}/${FILENAME}.key" -out "${OUTPUT_DIR}/${FILENAME}.csr"
    echo "generate $FILENAME certificate: DONE."

    echo "sign $FILENAME CSR..."
    # NOTE: adding certificate extensions (here with -extensions v3_ext) forces
    # the certificate version to 3. This is important as rustls seems to fail
    # processing X.509 certificate versions below "3".
    openssl x509 -req -in "${OUTPUT_DIR}/${FILENAME}.csr" -days 365 -CA "${OUTPUT_DIR}"/ca.crt -CAkey "${OUTPUT_DIR}"/ca.key -CAcreateserial -out "${OUTPUT_DIR}/${FILENAME}.crt"  -copy_extensions copyall
    echo "sign $FILENAME CSR: DONE."

    echo "pack $FILENAME key and signed $FILENAME certificate into an identity file..."
    cat "${OUTPUT_DIR}/${FILENAME}".key "${OUTPUT_DIR}/${FILENAME}".crt >> "${OUTPUT_DIR}/${FILENAME}".id
    echo "pack $FILENAME ID: DONE."
}

generate_key_cert_id scl-api server
generate_key_cert_id etcd server
generate_key_cert_id openapi-proxy-server server
generate_key_cert_id compute-node-0-api server
generate_key_cert_id compute-node-1-api server

generate_key_cert_id scl-api-etcd-client client
generate_key_cert_id scl-scheduler-ctrl client
generate_key_cert_id scl-vm-ctrl client
generate_key_cert_id scl-local-l2-net-ctrl client
generate_key_cert_id scl-local-l3-net-ctrl client
generate_key_cert_id scl-local-vol-ctrl client
generate_key_cert_id sclctl client
generate_key_cert_id openapi-proxy client

# Revocation

# Generate an extra certificate specifically for the revocation test
generate_key_cert_id sclctl-revoked client

# Revoke sclctl-revoked certificate
openssl ca \
    -revoke "${OUTPUT_DIR}"/sclctl-revoked.crt \
    -crl_reason keyCompromise \
    -config ca.cnf

# Generate an extra certificate specifically for the revocation test
generate_key_cert_id scl-api-revoked server

# Revoke sclctl-revoked certificate
openssl ca \
    -revoke "${OUTPUT_DIR}"/scl-api-revoked.crt \
    -crl_reason keyCompromise \
    -config ca.cnf

# Generate CRL in PEM format
openssl ca \
    -config ca.cnf \
    -gencrl \
    -out "${OUTPUT_DIR}"/ca.crl
