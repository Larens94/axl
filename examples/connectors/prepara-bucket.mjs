// Crea il bucket locale e permette il caricamento dal browser (solo sviluppo).
import { CreateBucketCommand, PutBucketCorsCommand, S3Client } from "@aws-sdk/client-s3";

const env = process.env;
const client = new S3Client({
  endpoint: env.S3_ENDPOINT,
  region: env.S3_REGION,
  forcePathStyle: true,
  credentials: { accessKeyId: env.S3_ACCESS_KEY, secretAccessKey: env.S3_SECRET_KEY },
});
await client.send(new CreateBucketCommand({ Bucket: env.S3_BUCKET })).catch((error) => {
  if (!/BucketAlready/.test(error.name)) throw error;
});
await client.send(
  new PutBucketCorsCommand({
    Bucket: env.S3_BUCKET,
    CORSConfiguration: {
      CORSRules: [
        { AllowedOrigins: [env.APP_URL], AllowedMethods: ["GET", "PUT"], AllowedHeaders: ["*"] },
      ],
    },
  }),
);
