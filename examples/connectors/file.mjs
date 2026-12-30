import { GetObjectCommand, PutObjectCommand, S3Client } from "@aws-sdk/client-s3";
import { getSignedUrl } from "@aws-sdk/s3-request-presigner";
import { serve } from "./axl-connector.mjs";

const client = (config) =>
  new S3Client({
    endpoint: config.endpoint,
    region: config.regione,
    forcePathStyle: true,
    // A presigned upload cannot carry a checksum of a body not yet known.
    requestChecksumCalculation: "WHEN_REQUIRED",
    credentials: { accessKeyId: config.access_key, secretAccessKey: config.secret_key },
  });

await serve({
  async firma_caricamento(input, config) {
    const command = new PutObjectCommand({
      Bucket: config.bucket,
      Key: input.chiave,
      ContentType: input.tipo,
      ContentLength: input.dimensione,
    });
    // Type and size are signed: a different file is refused by the storage.
    const url = await getSignedUrl(client(config), command, {
      expiresIn: config.scade_secondi,
      signableHeaders: new Set(["host", "content-type", "content-length"]),
    });
    return { url, scade_secondi: config.scade_secondi };
  },
  async firma_lettura(chiave, config) {
    const command = new GetObjectCommand({
      Bucket: config.bucket,
      Key: chiave,
      ResponseContentDisposition: "attachment",
    });
    const url = await getSignedUrl(client(config), command, { expiresIn: config.scade_secondi });
    return { url, scade_secondi: config.scade_secondi };
  },
});
