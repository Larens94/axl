import nodemailer from "nodemailer";
import { serve } from "./axl-connector.mjs";

await serve({
  async invia(input, config) {
    const sent = await nodemailer.createTransport(config.smtp_url).sendMail({
      from: config.mittente,
      to: input.destinatario,
      subject: input.oggetto,
      text: input.testo,
      messageId: `<${input.id}@axl>`,
    });
    return { id: sent.messageId };
  },
});
