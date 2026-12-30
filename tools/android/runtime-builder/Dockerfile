# The caller MUST verify the local base image ID before building this extension,
# then freeze the resulting image ID and package inventory before any JDK run.
# This bootstrap is not, by itself, a completed reproducible-runtime proof.
ARG BASE_IMAGE=ugn-linux-builder:20261230
FROM ${BASE_IMAGE}
USER root
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    autoconf automake file zip unzip libcups2-dev libfontconfig1-dev \
    && mkdir -p /opt/ugn-jre-builder \
    && dpkg-query -W -f='${Package}\t${Version}\n' | LC_ALL=C sort > /opt/ugn-jre-builder/packages.tsv \
    && rm -rf /var/lib/apt/lists/*
ENV LANG=C.UTF-8 LC_ALL=C.UTF-8
