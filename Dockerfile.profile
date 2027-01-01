# syntax=docker/dockerfile:1.7
ARG BASE_IMAGE=cfsolve-base:latest
FROM ${BASE_IMAGE}

ARG PROFILE=mac

COPY profiles/${PROFILE}/ /app/profiles/${PROFILE}/
ENV CF_MACHINE=/app/profiles/${PROFILE}
