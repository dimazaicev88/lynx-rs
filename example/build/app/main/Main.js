import { app$user$User } from "../user/User.js";
import { app$greeting$GreetingService } from "../greeting/GreetingService.js";
const user = new app$user$User("1", "Lynx");
const greetings = new app$greeting$GreetingService("Hello");
console.log(greetings.greet(user));
