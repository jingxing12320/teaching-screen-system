import { Entity, PrimaryGeneratedColumn, Column, ManyToOne, CreateDateColumn } from 'typeorm';
import { ReservationActivity } from './reservation-activity.entity';
import { TimeSlot } from './time-slot.entity';
@Entity()
export class StudentVote {
  @PrimaryGeneratedColumn()
  id: number;

  @ManyToOne(() => ReservationActivity)
  activity: ReservationActivity;

  @Column()
  studentId: string; // 学号

  @ManyToOne(() => TimeSlot)
  timeSlot: TimeSlot; // 投给了哪个时间段

// 直接用这个装饰器，它会自动适配任何数据库（SQLite会自动转成 datetime）
  @CreateDateColumn()
  createdAt: Date;
}